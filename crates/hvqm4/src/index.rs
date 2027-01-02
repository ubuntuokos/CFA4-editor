//! A packet index of an in-memory H4M file: where every video packet sits, in decoding order.
//!
//! The index reads only the 68-byte header, the 20-byte block headers and the 8-byte packet
//! headers; it does not decode anything. It lets a caller decode one GOP (a container block) from
//! its start instead of walking the file from the beginning (CB-29.3).

use alloc::vec::Vec;

use crate::{
    Error, FrameType, Header,
    error::{Result, be16, be32},
};

/// One video packet of an H4M file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoPacketRef {
    /// Picture type of the packet.
    pub kind: FrameType,
    /// Presentation index of the picture, counted from the first frame of the file.
    pub display_index: u32,
    /// Presentation index of the first picture of the block (GOP) the packet belongs to.
    pub block_first: u32,
    /// Offset of the compressed picture in the file (after the packet's 4-byte display index).
    pub offset: usize,
    /// Length of the compressed picture in bytes.
    pub len: usize,
}

impl VideoPacketRef {
    /// The compressed picture, as [`VideoPacketDecoder::decode`](crate::VideoPacketDecoder::decode) takes it.
    pub fn of(self, input: &[u8]) -> &[u8] {
        input.get(self.offset..self.offset.saturating_add(self.len)).unwrap_or(&[])
    }
}

/// Every video packet of `input` in decoding order, checked against the block structure the
/// file declares. Input that does not add up is an error, never a panic.
pub fn video_packets(input: &[u8]) -> Result<Vec<VideoPacketRef>> {
    let header = Header::parse(input)?;
    let declared = usize::try_from(header.video_frames).map_err(|_| Error::Limit("frame count"))?;
    // every packet costs at least its 8-byte header and 4-byte display index
    if declared > input.len() / 12 {
        return Err(Error::Truncated);
    }
    let mut packets = Vec::new();
    packets.try_reserve(declared)?;
    let mut pos = Header::SIZE;
    let mut seen_video = 0u32;
    let mut seen_audio = 0u32;
    for _ in 0..header.blocks {
        let block = input.get(pos..pos.checked_add(20).ok_or(Error::Truncated)?).ok_or(Error::Truncated)?;
        if be32(block, 16)? != 0x0100_0000 {
            return Err(Error::Invalid("container block marker"));
        }
        let mut remaining = be32(block, 4)?;
        let video = be32(block, 8)?;
        let audio = be32(block, 12)?;
        if video > header.video_frames - seen_video || audio > header.audio_packets - seen_audio {
            return Err(Error::Invalid("block frame count exceeds file total"));
        }
        pos += 20;
        let (mut left_video, mut left_audio) = (video, audio);
        while left_video + left_audio > 0 {
            let head = input.get(pos..pos.checked_add(8).ok_or(Error::Truncated)?).ok_or(Error::Truncated)?;
            let size = be32(head, 4)?;
            remaining = remaining.checked_sub(8).ok_or(Error::Invalid("packet header exceeds block"))?;
            remaining = remaining.checked_sub(size).ok_or(Error::Invalid("packet exceeds block"))?;
            let body = pos + 8;
            let end = body.checked_add(size as usize).ok_or(Error::Truncated)?;
            if end > input.len() {
                return Err(Error::Truncated);
            }
            match be16(head, 0)? {
                0 => left_audio = left_audio.checked_sub(1).ok_or(Error::Invalid("too many audio packets"))?,
                1 => {
                    let kind = FrameType::try_from(be16(head, 2)?)?;
                    if left_video == 0 {
                        return Err(Error::Invalid("too many video packets"));
                    }
                    if size > header.max_video_packet_size {
                        return Err(Error::Invalid("packet exceeds declared maximum"));
                    }
                    if left_video == video && kind != FrameType::I {
                        return Err(Error::Invalid("GOP must start with an I frame"));
                    }
                    let display = be32(input.get(body..end).unwrap_or(&[]), 0)?;
                    if display >= video {
                        return Err(Error::Invalid("display index outside GOP"));
                    }
                    left_video -= 1;
                    packets.push(VideoPacketRef {
                        kind,
                        display_index: seen_video + display,
                        block_first: seen_video,
                        offset: body + 4,
                        len: size as usize - 4,
                    });
                }
                _ => return Err(Error::Invalid("unknown packet kind")),
            }
            pos = end;
        }
        if remaining != 0 {
            return Err(Error::Invalid("container block size mismatch"));
        }
        seen_video += video;
        seen_audio += audio;
    }
    if seen_video != header.video_frames || seen_audio != header.audio_packets {
        return Err(Error::Invalid("total frame count mismatch"));
    }
    Ok(packets)
}
