// SPDX-License-Identifier: AGPL-3.0-or-later
//! Machine à états du protocole : notifications fragmentées, délais dépassés, erreurs de l'imprimante.

use kabel_core::niimbot::packet::{gen, parse_packet_bundle, Packet};
use kabel_core::niimbot::protocol::{clamp_copies, clamp_density, heartbeat_packet, parse_heartbeat, Action, Connector, Request};

#[test]
fn trame_et_somme() {
    assert_eq!(gen::connect().to_bytes().unwrap(), [0x03, 0x55, 0x55, 0xc1, 0x01, 0x01, 0xc1, 0xaa, 0xaa]);
    assert_eq!(gen::set_page_size_4b(320, 96).to_bytes().unwrap(), [0x55, 0x55, 0x13, 0x04, 0x01, 0x40, 0x00, 0x60, 0x36, 0xaa, 0xaa]);
    let two = [gen::print_status().to_bytes().unwrap(), gen::print_end().to_bytes().unwrap()].concat();
    assert_eq!(parse_packet_bundle(&two).unwrap().len(), 2);
    assert!(parse_packet_bundle(&two[..5]).is_err());
}

#[test]
fn reponse_fragmentee() {
    let mut r = Request::new(heartbeat_packet(Some(3)), 500);
    assert!(matches!(r.next(), Action::Send { response_timeout_ms: Some(500), .. }));
    assert!(matches!(r.next(), Action::Await { timeout_ms: 500 }));
    let resp = Packet::new(0xd9, [0, 0, 3, 30, 0, 0, 1, 0, 1]).to_bytes().unwrap();
    r.receive(&resp[..4]);
    assert!(r.awaiting());
    r.receive(&resp[4..]);
    assert_eq!(r.next(), Action::Done);
    let h = parse_heartbeat(r.response().unwrap(), Some(2304)).unwrap();
    assert_eq!((h.battery_percents, h.lid_closed, h.paper_inserted), (Some(75), Some(true), Some(true)));
}

#[test]
fn delai_depasse_a_la_connexion() {
    let mut c = Connector::new();
    assert!(matches!(c.next(), Action::Send { .. }));
    assert!(matches!(c.next(), Action::Await { .. }));
    c.timeout();
    match c.next() {
        Action::Failed(e) => assert_eq!(e.message, "Unable to perform initial negotiate: Error: Timeout waiting response (waited for c2)"),
        a => panic!("{a:?}"),
    }
}

#[test]
fn erreur_imprimante() {
    let mut r = Request::new(gen::page_start(), 1000);
    r.next();
    r.receive(&Packet::new(0xdb, [2]).to_bytes().unwrap());
    match r.next() {
        Action::Failed(e) => {
            assert_eq!(e.message, "Print error 2: LackPaper");
            assert_eq!(e.printer_error, Some(2));
        }
        a => panic!("{a:?}"),
    }
}

#[test]
fn bornes_kabel() {
    assert_eq!((clamp_copies(0.0), clamp_copies(2.5), clamp_copies(500.0)), (1, 3, 99));
    assert_eq!((clamp_density(0.0, 1, 3), clamp_density(5.0, 1, 3)), (1, 3));
}
