use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{ACTION_INTERFACE, skipped_without};
use crate::tree::Field;
use crate::tree::properties::liveness::Liveness;
use crate::tree::properties::node_read::COMPONENT_INTERFACE;

/// An Action object: `count` for `NActions` (`None` leaves the property out),
/// `names` for `GetName(i)` (`None` refuses the call), and `listed` for
/// `GetActions`, whose calls are counted.
struct FakeAction {
    count: Option<i32>,
    names: Vec<Option<&'static str>>,
    listed: Vec<&'static str>,
    get_actions_calls: Arc<AtomicUsize>,
}

#[zbus::interface(name = "org.a11y.atspi.Action")]
impl FakeAction {
    fn get_name(&self, index: i32) -> zbus::fdo::Result<String> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.names.get(index).copied().flatten())
            .map(str::to_owned)
            .ok_or_else(|| zbus::fdo::Error::NotSupported("GetName".to_owned()))
    }

    fn get_actions(&self) -> Vec<(String, String, String)> {
        self.get_actions_calls.fetch_add(1, Ordering::SeqCst);
        self.listed
            .iter()
            .map(|name| ((*name).to_owned(), String::new(), String::new()))
            .collect()
    }

    #[zbus(property, name = "NActions")]
    fn n_actions(&self) -> zbus::fdo::Result<i32> {
        self.count
            .ok_or_else(|| zbus::fdo::Error::UnknownProperty("NActions".to_owned()))
    }
}

/// The names `read_actions` gives for `action`, and how often it asked
/// `GetActions`.
fn read_names(action: FakeAction) -> (Field<Vec<String>>, usize) {
    use zbus::connection::Builder;

    let calls = action.get_actions_calls.clone();
    let (near, far) = std::os::unix::net::UnixStream::pair().unwrap();
    let (client, server) = zbus::block_on(futures_lite::future::zip(
        Builder::async_io_unix_stream(near).p2p().build(),
        Builder::async_io_unix_stream(far)
            .server(zbus::Guid::generate())
            .unwrap()
            .p2p()
            .serve_at("/node", action)
            .unwrap()
            .build(),
    ));
    let _server = server.unwrap();
    let element = crate::tree::AtspiElement::new(":1.1", "/node", 1);
    let interfaces = Field::Present(vec![ACTION_INTERFACE.to_owned()]);
    let actions = zbus::block_on(super::read_actions(
        &client.unwrap(),
        &element,
        &interfaces,
        Liveness::Alive,
    ))
    .expect("the action read finishes");
    (actions, calls.load(Ordering::SeqCst))
}

/// at-spi2-atk 2.38 aborts the application inside `GetActions`.
#[test]
fn actions_are_counted_by_nactions_and_never_listed_with_get_actions() {
    let (actions, get_actions_calls) = read_names(FakeAction {
        count: Some(2),
        names: vec![Some("click"), Some("press")],
        listed: vec!["junk", "junk"],
        get_actions_calls: Arc::default(),
    });
    assert_eq!(
        actions,
        Field::Present(vec!["click".to_owned(), "press".to_owned()])
    );
    assert_eq!(get_actions_calls, 0);
}

#[test]
fn an_unreadable_count_falls_back_to_get_actions() {
    let (actions, get_actions_calls) = read_names(FakeAction {
        count: None,
        names: vec![Some("click"), None],
        listed: vec!["listed-click", "listed-press"],
        get_actions_calls: Arc::default(),
    });
    assert_eq!(
        actions,
        Field::Present(vec!["click".to_owned(), "listed-press".to_owned()])
    );
    assert_eq!(get_actions_calls, 1);
}

#[test]
fn a_refused_name_takes_its_listed_fallback() {
    let (actions, get_actions_calls) = read_names(FakeAction {
        count: Some(2),
        names: vec![Some("click"), None],
        listed: vec!["listed-click", "listed-press"],
        get_actions_calls: Arc::default(),
    });
    assert_eq!(
        actions,
        Field::Present(vec!["click".to_owned(), "listed-press".to_owned()])
    );
    assert_eq!(get_actions_calls, 1);
}

#[test]
fn a_counted_read_names_at_most_the_cap() {
    let (actions, _) = read_names(FakeAction {
        count: Some(10_000),
        names: vec![Some("click"); 100],
        listed: Vec::new(),
        get_actions_calls: Arc::default(),
    });
    let Field::Present(names) = actions else {
        panic!("a counted read is present");
    };
    assert_eq!(names.len(), 64);
}

#[test]
fn action_name_transport_loss_cannot_use_the_listed_fallback() {
    let connection = crate::tree::live::test_support::closed_connection();
    let element = crate::tree::AtspiElement::new(":1.1", "/button", 1);
    let error = zbus::block_on(super::action_name(
        &connection,
        &element,
        0,
        "click".to_owned(),
    ))
    .expect_err("transport loss must end observation");
    assert_eq!(error.code, agent_desktop_core::ErrorCode::Internal);
}

fn listed(names: &[&str]) -> Field<Vec<String>> {
    Field::Present(names.iter().map(|name| (*name).to_owned()).collect())
}

#[test]
fn an_advertised_interface_is_read() {
    let interfaces = listed(&[COMPONENT_INTERFACE]);
    assert!(skipped_without::<()>(&interfaces, COMPONENT_INTERFACE).is_none());
}

#[test]
fn an_unadvertised_interface_is_absent() {
    let interfaces = listed(&[COMPONENT_INTERFACE]);
    assert_eq!(
        skipped_without::<()>(&interfaces, ACTION_INTERFACE),
        Some(Field::Absent)
    );
}

#[test]
fn an_unreadable_interface_list_makes_the_dependent_field_a_failure() {
    let interfaces = Field::Failed("timed out".to_owned());
    let skipped = skipped_without::<()>(&interfaces, ACTION_INTERFACE);
    assert!(skipped.is_some_and(|field| field.is_failed()));
}
