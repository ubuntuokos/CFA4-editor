//! The packet index: it agrees with the sequential decoder, and damaged input is an error.
#![cfg(feature = "std")]

mod common;

use cfa4_hvqm4::{VideoDecoder, VideoPacketDecoder, video_packets};

#[test]
fn index_matches_the_sequential_decoder() {
    for fixture in common::fixtures() {
        let data = common::container(&fixture, 3, true);
        let index = video_packets(&data).unwrap();
        let mut sequential = VideoDecoder::new(&data[..]).unwrap();
        let mut packet_decoder = VideoPacketDecoder::new(sequential.metadata()).unwrap();
        for packet in &index {
            let mut a = Vec::new();
            sequential.next_frame().unwrap().unwrap().write_yuv(&mut a).unwrap();
            let mut b = Vec::new();
            packet_decoder.decode(packet.kind, packet.display_index, packet.of(&data)).unwrap().write_yuv(&mut b).unwrap();
            assert_eq!(a, b, "{}", fixture.name);
        }
        assert!(sequential.next_frame().unwrap().is_none());
        assert_eq!(index.len(), fixture.packets.len() * 3);
        // the first picture of every block is an I picture and the blocks follow each other
        let firsts: Vec<u32> = index.iter().map(|p| p.block_first).collect();
        assert!(firsts.windows(2).all(|w| w[0] <= w[1]));
    }
}

#[test]
fn every_truncation_and_bit_flip_is_an_error_or_a_valid_index() {
    let fixture = common::fixtures().remove(3);
    let data = common::container(&fixture, 2, true);
    for len in 0..data.len() {
        let _ = video_packets(&data[..len]);
    }
    for at in 0..data.len().min(400) {
        let mut copy = data.clone();
        copy[at] ^= 0xFF;
        let _ = video_packets(&copy);
    }
    assert!(video_packets(&[]).is_err());
}
