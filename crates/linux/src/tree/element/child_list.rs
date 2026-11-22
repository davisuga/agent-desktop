use agent_desktop_core::{AdapterError, ErrorCode};
use zbus::Connection;

use crate::system::ACCESSIBLE_INTERFACE;
use crate::tree::properties::liveness::Liveness;
use crate::tree::properties::node_read::{call, child_count_is_huge, read_children};
use crate::tree::{AtspiElement, ChildAddress, Field};

/// The children of an object as `GetChildren` lists them, with the null
/// placeholder entries removed.
pub(crate) async fn list_children(
    connection: &Connection,
    element: &AtspiElement,
) -> Result<Vec<ChildAddress>, AdapterError> {
    // BELONG PATCH: see node_read::HUGE_CHILD_COUNT.
    if child_count_is_huge(connection, element).await {
        return Ok(Vec::new());
    }
    let reply = call(
        connection,
        element,
        ACCESSIBLE_INTERFACE,
        "GetChildren",
        &(),
    )
    .await;
    match read_children(reply, Liveness::Alive)? {
        Field::Present(children) => Ok(children),
        Field::Absent => Ok(Vec::new()),
        Field::Failed(detail) => Err(AdapterError::new(
            ErrorCode::Internal,
            "The children of the accessible object could not be listed",
        )
        .with_platform_detail(detail)),
    }
}
