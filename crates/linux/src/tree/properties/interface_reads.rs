use agent_desktop_core::AdapterError;
use zbus::Connection;
use zbus::zvariant::OwnedValue;

use super::liveness::Liveness;
use super::node_read::{COMPONENT_INTERFACE, call, deserialize, field};
use crate::tree::element::bounded::collect_bounded;
use crate::tree::{AtspiElement, Extents, Field};

const ACTION_INTERFACE: &str = "org.a11y.atspi.Action";
const ACTION_NAMES_IN_FLIGHT: usize = 4;
/// At most this many actions are named from an `NActions` count.
const MAX_COUNTED_ACTIONS: i32 = 64;
const SCREEN_COORDINATES: u32 = 0;

/// `None` when the interface is advertised and its reads should go ahead.
/// When the interface list itself could not be read, nothing is known about
/// the interface, so the dependent field is a failure and not an absence.
pub(in crate::tree) fn skipped_without<T>(
    interfaces: &Field<Vec<String>>,
    name: &str,
) -> Option<Field<T>> {
    match interfaces {
        Field::Present(list) if list.iter().any(|entry| entry == name) => None,
        Field::Present(_) | Field::Absent => Some(Field::Absent),
        Field::Failed(detail) => Some(Field::Failed(format!(
            "interface list unavailable, {name} not checked: {detail}"
        ))),
    }
}

pub(in crate::tree) async fn read_extents(
    connection: &Connection,
    element: &AtspiElement,
    interfaces: &Field<Vec<String>>,
    liveness: Liveness,
) -> Result<Field<Extents>, AdapterError> {
    if let Some(skipped) = skipped_without(interfaces, COMPONENT_INTERFACE) {
        return Ok(skipped);
    }
    let reply = call(
        connection,
        element,
        COMPONENT_INTERFACE,
        "GetExtents",
        &(SCREEN_COORDINATES,),
    )
    .await;
    field(deserialize::<(i32, i32, i32, i32)>(reply), liveness).map(|read| {
        read.map(|(x, y, width, height)| Extents {
            x,
            y,
            width,
            height,
        })
    })
}

/// The machine name `GetName(index)` gives, or `None` when the method is
/// refused or the name is empty. Connection loss ends the read.
async fn named_action(
    connection: &Connection,
    element: &AtspiElement,
    index: i32,
) -> Result<Option<String>, AdapterError> {
    let reply = call(connection, element, ACTION_INTERFACE, "GetName", &(index,)).await;
    match deserialize::<String>(reply) {
        Ok(name) if !name.is_empty() => Ok(Some(name)),
        Err(error) if crate::system::is_connection_failure(&error) => {
            Err(crate::system::classify(&error))
        }
        _ => Ok(None),
    }
}

async fn action_name(
    connection: &Connection,
    element: &AtspiElement,
    index: i32,
    listed: String,
) -> Result<String, AdapterError> {
    Ok(named_action(connection, element, index)
        .await?
        .unwrap_or(listed))
}

/// The `NActions` property: how many actions the element has.
async fn action_count(
    connection: &Connection,
    element: &AtspiElement,
    liveness: Liveness,
) -> Result<Field<i32>, AdapterError> {
    let reply = call(
        connection,
        element,
        crate::system::PROPERTIES_INTERFACE,
        "Get",
        &(ACTION_INTERFACE, "NActions"),
    )
    .await;
    Ok(match field(deserialize::<OwnedValue>(reply), liveness)? {
        Field::Present(value) => match value.downcast_ref::<i32>() {
            Ok(count) => Field::Present(count),
            Err(error) => Field::Failed(error.to_string()),
        },
        Field::Absent => Field::Absent,
        Field::Failed(detail) => Field::Failed(detail),
    })
}

/// The element's actions as `GetActions` lists them, each named by
/// `GetName(i)` where that answers.
async fn listed_actions(
    connection: &Connection,
    element: &AtspiElement,
    liveness: Liveness,
) -> Result<Field<Vec<(String, String, String)>>, AdapterError> {
    let reply = call(connection, element, ACTION_INTERFACE, "GetActions", &()).await;
    field(
        deserialize::<Vec<(String, String, String)>>(reply),
        liveness,
    )
}

/// `GetName(i)` is the only call that returns the machine name on every
/// toolkit: `GetActions` returns empty names on Chromium and junk on Gecko.
/// The count comes from the `NActions` property, so `GetActions` stays off
/// the bus where it isn't needed: at-spi2-atk 2.38 (Ubuntu 22.04) aborts the
/// application inside its `GetActions` handler (a bad `a(sss)` serializer,
/// fixed in at-spi2-core dc0dc33). `GetActions` is still asked when the
/// count is unreadable, and for the listed fallback of an index whose
/// `GetName` is refused. Connection loss ends the read.
pub(in crate::tree) async fn read_actions(
    connection: &Connection,
    element: &AtspiElement,
    interfaces: &Field<Vec<String>>,
    liveness: Liveness,
) -> Result<Field<Vec<String>>, AdapterError> {
    if let Some(skipped) = skipped_without(interfaces, ACTION_INTERFACE) {
        return Ok(skipped);
    }
    let Field::Present(count) = action_count(connection, element, liveness).await? else {
        return read_listed_actions(connection, element, liveness).await;
    };
    let named = collect_bounded(
        ACTION_NAMES_IN_FLIGHT,
        (0..count.clamp(0, MAX_COUNTED_ACTIONS))
            .map(|index| named_action(connection, element, index)),
    )
    .await
    .into_iter()
    .collect::<Result<Vec<_>, _>>()?;
    if named.iter().all(Option::is_some) {
        return Ok(Field::Present(named.into_iter().flatten().collect()));
    }
    Ok(match listed_actions(connection, element, liveness).await? {
        Field::Present(entries) => Field::Present(
            named
                .into_iter()
                .enumerate()
                .map(|(index, name)| {
                    name.or_else(|| entries.get(index).map(|(listed, _, _)| listed.clone()))
                        .unwrap_or_default()
                })
                .collect(),
        ),
        Field::Absent => Field::Absent,
        Field::Failed(detail) => Field::Failed(detail),
    })
}

/// The read before `NActions`: `GetActions` for the count and fallbacks.
async fn read_listed_actions(
    connection: &Connection,
    element: &AtspiElement,
    liveness: Liveness,
) -> Result<Field<Vec<String>>, AdapterError> {
    Ok(match listed_actions(connection, element, liveness).await? {
        Field::Present(entries) => Field::Present(
            collect_bounded(
                ACTION_NAMES_IN_FLIGHT,
                entries
                    .into_iter()
                    .enumerate()
                    .map(|(index, (name, _, _))| {
                        action_name(connection, element, index as i32, name)
                    }),
            )
            .await
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?,
        ),
        Field::Absent => Field::Absent,
        Field::Failed(detail) => Field::Failed(detail),
    })
}

#[cfg(test)]
#[path = "interface_reads_tests.rs"]
mod tests;
