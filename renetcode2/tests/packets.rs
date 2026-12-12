use renetcode2::{
    ClientAuthentication, ConnectToken, NetcodeClient, NetcodeServer, ServerAuthentication, ServerConfig, ServerResult, ServerSocketConfig,
};
use std::{net::SocketAddr, time::Duration};

const KEY: &[u8; 32] = b"an example very very secret key.";
const PROTOCOL_ID: u64 = 7;
const CLIENT_ID: u64 = 4;

fn client_addr() -> SocketAddr {
    "127.0.0.1:3000".parse().unwrap()
}

fn new_server() -> NetcodeServer {
    NetcodeServer::new(ServerConfig {
        current_time: Duration::ZERO,
        max_token_lifetime: 30,
        max_clients: 16,
        protocol_id: PROTOCOL_ID,
        sockets: vec![ServerSocketConfig::new(vec!["127.0.0.1:5000".parse().unwrap()])],
        authentication: ServerAuthentication::Secure { private_key: *KEY },
    })
}

fn new_client(server: &NetcodeServer) -> NetcodeClient {
    let connect_token = ConnectToken::generate(Duration::ZERO, PROTOCOL_ID, 30, CLIENT_ID, 5, 0, server.addresses(0), None, KEY).unwrap();
    NetcodeClient::new(Duration::ZERO, ClientAuthentication::Secure { connect_token }).unwrap()
}

/// A server that has accepted a client's request but not yet its response.
fn server_with_a_client_in_its_handshake() -> (NetcodeServer, NetcodeClient) {
    let mut server = new_server();
    let mut client = new_client(&server);
    client.update(Duration::ZERO);
    let (request, _) = client.generate_ping().unwrap();
    match server.process_packet(0, client_addr(), request) {
        ServerResult::ConnectionAccepted { payload, .. } => client.process_packet(payload),
        other => panic!("expected ConnectionAccepted, got {other:?}"),
    };
    assert!(!server.is_client_connected(CLIENT_ID));
    (server, client)
}

/// A server with one client connected from `client_addr()`.
fn server_with_a_connected_client() -> NetcodeServer {
    let (mut server, mut client) = server_with_a_client_in_its_handshake();
    client.update(Duration::ZERO);
    let (response, _) = client.generate_ping().unwrap();
    match server.process_packet(0, client_addr(), response) {
        ServerResult::ClientConnected { payload, .. } => client.process_packet(payload),
        other => panic!("expected ClientConnected, got {other:?}"),
    };
    assert!(server.is_client_connected(CLIENT_ID));
    server
}

/// 1. The high four bits of the first byte say how many bytes of sequence
/// number follow. Nine or more overruns an 8-byte array. Panics in any build.
#[test]
fn a_sequence_length_over_8() {
    let mut server = server_with_a_connected_client();
    let mut packet = [0u8; 18];
    packet[0] = 0x94; // keep-alive (4), claiming 9 bytes of sequence number
    assert!(matches!(
        server.process_packet(0, client_addr(), &mut packet),
        ServerResult::Error { .. }
    ));
}

/// 1 again, from the address of a client still in its handshake.
#[test]
fn a_sequence_length_over_8_during_the_handshake() {
    let (mut server, _client) = server_with_a_client_in_its_handshake();
    let mut packet = [0u8; 18];
    packet[0] = 0x94;
    assert!(matches!(
        server.process_packet(0, client_addr(), &mut packet),
        ServerResult::Error { .. }
    ));
}

/// 1 again, handed to a client. `renet2_netcode` hands a client only the
/// packets whose source is the server's address.
#[test]
fn a_sequence_length_over_8_sent_to_a_client() {
    let mut client = new_client(&new_server());
    let mut packet = [0u8; 18];
    packet[0] = 0x94;
    assert!(client.process_packet(&mut packet).is_none());
}

/// 2. Eighteen bytes pass the length check, but after the prefix byte and
/// 8 bytes of sequence number only 9 remain, fewer than the 16-byte tag.
/// Panics in any build.
#[test]
fn a_packet_too_short_for_its_tag() {
    let mut server = server_with_a_connected_client();
    let mut packet = [0u8; 18];
    packet[0] = 0x84; // keep-alive (4) with 8 bytes of sequence number
    packet[1..9].copy_from_slice(&1000u64.to_le_bytes()); // a sequence number not yet seen
    assert!(matches!(
        server.process_packet(0, client_addr(), &mut packet),
        ServerResult::Error { .. }
    ));
}

/// 3. The replay check adds 256 to the sequence number before the packet is
/// authenticated. Panics only where overflow is checked, as in a debug build.
#[test]
fn a_sequence_number_near_the_maximum() {
    let mut server = server_with_a_connected_client();
    let mut packet = [0u8; 64];
    packet[0] = 0x84; // keep-alive (4) with 8 bytes of sequence number
    packet[1..9].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(matches!(
        server.process_packet(0, client_addr(), &mut packet),
        ServerResult::Error { .. }
    ));
}
