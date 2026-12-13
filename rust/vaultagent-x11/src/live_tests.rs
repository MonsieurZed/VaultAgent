//! Tests X11 réels, ignorés par défaut (`cargo test -p vaultagent-x11 -- --ignored --test-threads=1`) : ils lancent
//! leur propre `Xvfb` et sautent proprement s'il est absent. Le display de l'utilisateur n'est jamais touché.

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ConnectionExt, EventMask};
use zeroize::Zeroizing;

use crate::error::{TypeError, X11Error};
use crate::input::type_text_on;
use crate::process::process_name;
use crate::raise::bring_to_front_on;
use crate::test_server::{XServer, announce, create_window, drain};
use crate::window::{foreground_on, visible_windows_on};

/// Titre factice des fenêtres de test.
const TITLE: &str = "Fenetre factice VaultAgent \u{e9}\u{20ac}";

/// Keycodes des appuis reçus dans la liste d'événements.
fn pressed(events: &[Event]) -> Vec<u8> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::KeyPress(key) => Some(key.detail),
            _ => None,
        })
        .collect()
}

#[test]
#[ignore = "lance un Xvfb"]
fn windows_are_listed_with_title_and_process() {
    let Some(server) = XServer::start() else { return };
    let session = server.session();
    let window = create_window(&session, TITLE);
    announce(&session, window);
    let listed = visible_windows_on(&session).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].title, TITLE);
    assert_eq!(listed[0].process_id, std::process::id());
    assert_eq!(Some(listed[0].process.clone()), process_name(std::process::id()));
    assert_eq!(foreground_on(&session).unwrap(), listed[0]);
}

#[test]
#[ignore = "lance un Xvfb"]
fn raising_sends_an_active_window_request() {
    let Some(server) = XServer::start() else { return };
    let session = server.session();
    let window = create_window(&session, TITLE);
    session
        .conn
        .change_window_attributes(
            session.root,
            &x11rb::protocol::xproto::ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_REDIRECT),
        )
        .unwrap();
    bring_to_front_on(&session, isize::try_from(window).unwrap()).unwrap();
    let request = drain(&session).into_iter().find_map(|event| match event {
        Event::ClientMessage(message) => Some(message),
        _ => None,
    });
    let message = request.expect("message client reçu");
    assert_eq!(message.type_, session.atoms.active_window);
    assert_eq!((message.window, message.data.as_data32()[0]), (window, 2));
}

#[test]
#[ignore = "lance un Xvfb"]
fn every_character_is_checked_before_it_is_typed() {
    let Some(server) = XServer::start() else { return };
    let session = server.session();
    create_window(&session, TITLE);
    let secret = Zeroizing::new("a\u{e9}\u{20ac}\u{1f600}".to_owned());
    let mut checks = 0;
    let typed = type_text_on(&session, &secret, || {
        checks += 1;
        Ok::<(), ()>(())
    })
    .unwrap();
    assert_eq!((typed, checks), (4, 4));
    let keys = pressed(&drain(&session));
    assert_eq!(keys.len(), 4);
    assert!(keys.iter().all(|&key| key == keys[0]));
    let setup = session.conn.setup();
    let mapping = session
        .conn
        .get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1);
    let reply = mapping.unwrap().reply().unwrap();
    let row = usize::from(keys[0] - setup.min_keycode) * usize::from(reply.keysyms_per_keycode);
    assert!(
        reply.keysyms[row..row + usize::from(reply.keysyms_per_keycode)]
            .iter()
            .all(|&keysym| keysym == 0)
    );
}

#[test]
#[ignore = "lance un Xvfb"]
fn a_refusal_stops_the_typing_at_once() {
    let Some(server) = XServer::start() else { return };
    let session = server.session();
    create_window(&session, TITLE);
    let secret = Zeroizing::new("abcdef".to_owned());
    let mut checks = 0;
    let outcome = type_text_on(&session, &secret, || {
        checks += 1;
        if checks > 2 { Err("target changed") } else { Ok(()) }
    });
    assert_eq!(
        outcome,
        Err(TypeError::Refused {
            reason: "target changed",
            typed: 2
        })
    );
    assert_eq!(checks, 3);
    assert_eq!(pressed(&drain(&session)).len(), 2);
}

#[test]
#[ignore = "lance un Xvfb"]
fn a_held_keyboard_stops_the_typing_before_any_key() {
    let Some(server) = XServer::start() else { return };
    let session = server.session();
    create_window(&session, TITLE);
    let locker = server.session();
    let grab = locker.conn.grab_keyboard(
        false,
        locker.root,
        x11rb::CURRENT_TIME,
        x11rb::protocol::xproto::GrabMode::ASYNC,
        x11rb::protocol::xproto::GrabMode::ASYNC,
    );
    assert_eq!(
        grab.unwrap().reply().unwrap().status,
        x11rb::protocol::xproto::GrabStatus::SUCCESS
    );
    let secret = Zeroizing::new("abc".to_owned());
    let outcome = type_text_on(&session, &secret, || Ok::<(), ()>(()));
    assert_eq!(outcome, Err(TypeError::X11(X11Error::KeyboardGrabbed)));
    assert!(pressed(&drain(&session)).is_empty());
}
