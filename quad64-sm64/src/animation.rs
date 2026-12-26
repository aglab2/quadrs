use crate::segments::Segments;
use crate::transform::Transform;
use quad64_core::Result;

const LATERAL_OFF: u16 = 0x08;
const VERTICAL_OFF: u16 = 0x10;
const DISABLED: u16 = 0x20;
const TRANSLATION_OFF: u16 = 0x40;

/// Reads the first frame of an animation, one part of the model after the other.
pub(crate) struct AnimationFrame<'a> {
    banks: Segments<'a>,
    area: Option<u8>,
    frame: u16,
    values: u32,
    attribute: u32,
    has_translation: [bool; 3],
    is_first: bool,
}

fn half(banks: Segments, address: u32, area: Option<u8>) -> Result<u16> {
    let bytes = banks.read(address, 2, area)?;
    Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
}

pub(crate) fn word(banks: Segments, address: u32, area: Option<u8>) -> Result<u32> {
    let bytes = banks.read(address, 4, area)?;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

impl<'a> AnimationFrame<'a> {
    pub(crate) fn new(banks: Segments<'a>, address: u32, area: Option<u8>) -> Result<Self> {
        let flags = half(banks, address, area)?;
        let has_translation = match flags {
            f if f & LATERAL_OFF != 0 => [false, true, false],
            f if f & VERTICAL_OFF != 0 => [true, false, true],
            f if f & (TRANSLATION_OFF | DISABLED) != 0 => [false; 3],
            _ => [true; 3],
        };
        // Only Mario has a height to scale the translation with, all others have 0.
        let is_scaled = half(banks, address + 2, area)? != 0;
        Ok(Self {
            banks,
            area,
            frame: half(banks, address + 4, area)?,
            values: word(banks, address + 0x0C, area)?,
            attribute: word(banks, address + 0x10, area)?,
            has_translation: has_translation.map(|has| has && !is_scaled),
            is_first: true,
        })
    }

    fn next(&mut self) -> Result<i16> {
        let count = half(self.banks, self.attribute, self.area)?;
        let first = half(self.banks, self.attribute + 2, self.area)?;
        self.attribute += 4;
        let index = u32::from(first) + u32::from(self.frame.min(count.saturating_sub(1)));
        Ok(half(self.banks, self.values + index * 2, self.area)? as i16)
    }

    pub(crate) fn part(&mut self, offset: [i16; 3]) -> Result<Transform> {
        let mut translation = offset.map(f32::from);
        if std::mem::take(&mut self.is_first) {
            for (axis, has) in self.has_translation.into_iter().enumerate() {
                let moved = self.next()?;
                if has {
                    translation[axis] += f32::from(moved);
                }
            }
        }
        let angles = [self.next()?, self.next()?, self.next()?];
        Ok(Transform::turned_part(angles, translation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segments::{SegmentBank, SegmentBanks, SegmentData};
    use std::sync::Arc;

    const HEADER: usize = 0x14;

    fn banks(flags: u16, start: u16) -> SegmentBanks {
        let mut halves = vec![flags, 0, start, 0, 0, 0];
        halves.extend([0x0500, HEADER as u16 + 24, 0x0500, HEADER as u16]);
        for attribute in [[1, 0], [1, 1], [1, 2], [2, 3], [1, 5], [1, 5]] {
            halves.extend(attribute);
        }
        halves.extend([10, 20, 30, 0, 0x4000, 0]);
        let mut banks = SegmentBanks::new();
        banks.insert(
            0x05,
            SegmentBank {
                rom_start: 0,
                is_compressed: false,
                data: SegmentData::Unpacked(Arc::new(
                    halves.iter().flat_map(|h: &u16| h.to_be_bytes()).collect(),
                )),
            },
            None,
        );
        banks
    }

    fn part(banks: &SegmentBanks) -> Transform {
        let mut frame = AnimationFrame::new(banks.with_rom(&[]), 0x0500_0000, None).unwrap();
        frame.part([1, 2, 3]).unwrap()
    }

    #[test]
    fn the_first_part_moves_as_far_as_its_flags_allow() {
        for (flags, want) in [
            (0, [11.0, 22.0, 33.0]),
            (LATERAL_OFF, [1.0, 22.0, 3.0]),
            (VERTICAL_OFF, [11.0, 2.0, 33.0]),
            (TRANSLATION_OFF, [1.0, 2.0, 3.0]),
        ] {
            assert_eq!(part(&banks(flags, 0)).translation, want);
        }
    }

    #[test]
    fn angles_are_those_of_the_start_frame_or_the_last_one_before_it() {
        let up = |start| part(&banks(TRANSLATION_OFF, start)).apply([0.0, 1.0, 0.0]);
        let near = |got: [f32; 3], want: [f32; 3]| {
            assert!((0..3).all(|i| (got[i] - want[i]).abs() < 1e-3), "{got:?}");
        };
        near(up(0), [1.0, 3.0, 3.0]);
        near(up(1), [1.0, 2.0, 4.0]);
        near(up(9), [1.0, 2.0, 4.0]);
    }

    #[test]
    fn missing_data_is_an_error() {
        let banks = banks(0, 0);
        assert!(AnimationFrame::new(banks.with_rom(&[]), 0x0600_0000, None).is_err());
        let mut frame = AnimationFrame::new(banks.with_rom(&[]), 0x0500_0000, None).unwrap();
        frame.attribute = 0x0500_FFF0;
        assert!(frame.part([0; 3]).is_err());
    }
}
