use super::*;
extern crate std;
use std::vec;
use std::vec::Vec;

// ------------------------------------------------------------------ synthetic VBIOS images

const BIT: usize = 0x40;
const PDATA: usize = 0x100;

/// A ROM with BIT 'P' v2 (data at `PDATA`, 0x80 bytes) whose slots in `slots` point at the
/// given tables, a DCB whose I2C table (at 0x300) holds one device (type 0x4e, address 0x80)
/// in entries of `i2c_es` bytes, and the extra `bytes` written at their offsets.
fn image(i2c_es: u8, slots: &[(usize, usize)], bytes: &[(usize, &[u8])]) -> Vec<u8> {
    let mut rom = vec![0u8; 0x1000];
    rom[BIT..BIT + 6].copy_from_slice(&[0xff, 0xb8, b'B', b'I', b'T', 0]);
    rom[BIT + 8..BIT + 11].copy_from_slice(&[12, 6, 1]);
    rom[BIT + 12..BIT + 18].copy_from_slice(&[b'P', 2, 0x80, 0, 0x00, 0x01]);
    rom[0x36..0x38].copy_from_slice(&0x200u16.to_le_bytes());
    rom[0x212..0x214].copy_from_slice(&0x300u16.to_le_bytes());
    rom[0x300..0x304].copy_from_slice(&[0x20, 4, 1, i2c_es]);
    rom[0x304..0x306].copy_from_slice(&[0x4e, 0x80]);
    for &(slot, at) in slots {
        rom[PDATA + slot..PDATA + slot + 4].copy_from_slice(&(at as u32).to_le_bytes());
    }
    for &(at, data) in bytes {
        rom[at..at + data.len()].copy_from_slice(data);
    }
    rom
}

fn vbios(rom: &[u8]) -> Vbios<'_> {
    Vbios::new(rom, BIT as u32, 0xffff, 0).unwrap()
}

fn group_index(class: u8) -> usize {
    GROUPS.iter().position(|g| g.class == class).unwrap()
}

/// What `emit` writes for the group of `class`, or `None` when it refuses the table.
fn run(rom: &[u8], class: u8) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; GROUPS[group_index(class)].region as usize];
    emit(&vbios(rom), group_index(class), &mut |at, b| {
        buf[at as usize] = b
    })?;
    Some(buf)
}

fn u32_at(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}

#[test]
fn vpstate_refuses_a_header_it_does_not_read_as_the_layout() {
    // version, header, entry, count, sub-entry, sub-entries
    let cases: [([u8; 6], bool); 5] = [
        ([0x20, 11, 2, 1, 4, 2], true),
        ([0x21, 11, 2, 1, 4, 2], false),
        ([0x20, 10, 2, 1, 4, 2], false),
        ([0x20, 11, 0, 1, 4, 2], false),
        ([0x20, 11, 2, 1, 3, 2], false),
    ];
    for (header, ok) in cases {
        let rom = image(1, &[(0x38, 0x400)], &[(0x400, &header[..])]);
        assert_eq!(run(&rom, 0x1b).is_some(), ok, "{header:?}");
    }
}

#[test]
fn vpstate_refuses_a_present_entry_after_a_gap() {
    // Three entries of 2 + 4 * 2 bytes after an 11-byte header: the first is absent (0xff), so
    // the present entries would not sit at the VBIOS positions the named indices name.
    let rom = image(
        1,
        &[(0x38, 0x400)],
        &[
            (0x400, &[0x20, 11, 2, 3, 4, 2][..]),
            (0x40b, &[0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0][..]),
            (0x415, &[0, 0, 0x00, 0x01, 0, 0, 0, 0, 0, 0][..]),
            (0x41f, &[0, 0, 0x00, 0x02, 0, 0, 0, 0, 0, 0][..]),
        ],
    );
    assert!(run(&rom, 0x1b).is_none());
}

#[test]
fn vpstate_numbers_present_entries_by_their_vbios_position() {
    // Two present entries and an absent third: the mask is 0b11, and record k is VBIOS entry k
    // (0x40 and 0x150), so a named index of 1 names the second record.
    let rom = image(
        1,
        &[(0x38, 0x400)],
        &[
            (0x400, &[0x20, 11, 2, 3, 4, 2][..]),
            (0x40b, &[0, 0, 0x00, 0x01, 0, 0, 0, 0, 0, 0][..]),
            (0x415, &[0, 0, 0x00, 0x02, 0, 0, 0, 0, 0, 0][..]),
            (0x41f, &[0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0][..]),
        ],
    );
    let buf = run(&rom, 0x1b).expect("a VPSTATE table with a trailing absent entry");
    assert_eq!(u32_at(&buf, 4), 2);
    assert_eq!(buf[8], 0b11);
    assert_eq!(u32_at(&buf, 0x40), 3);
    assert_eq!(u32_at(&buf, 0x48), 1);
    assert_eq!(u32_at(&buf, 0x150), 3);
    assert_eq!(u32_at(&buf, 0x158), 1);
    assert_eq!(u32_at(&buf, 0x260), 0);
}

#[test]
fn pwr_sensors_name_their_i2c_device_by_vbios_index() {
    // I2C table: entry 0 absent, entries 1 and 2 are INA3221s at 0x80 and 0x82. Sensor 0 names
    // device 1 and sensor 1 names device 2; each record keeps its device index at +0x0c.
    let mut rom = image(
        2,
        &[(0x28, 0x400)],
        &[
            (0x400, &[0x20, 4, 13, 2][..]),
            (0x404, &[1, 1][..]),
            (0x411, &[1, 2][..]),
        ],
    );
    rom[0x302] = 3;
    rom[0x304..0x306].copy_from_slice(&[0xff, 0x00]);
    rom[0x306..0x308].copy_from_slice(&[0x4e, 0x80]);
    rom[0x308..0x30a].copy_from_slice(&[0x4e, 0x82]);
    let sensors = run(&rom, 0x27).expect("two I2C power sensors");
    assert_eq!(u32_at(&sensors, 0x20), 0x4e);
    assert_eq!(sensors[0x20 + 0x0c], 1);
    assert_eq!(u32_at(&sensors, 0x20 + 0x3f0), 0x4e);
    assert_eq!(sensors[0x20 + 0x3f0 + 0x0c], 2);
    // The I2C slots are the VBIOS indices too: slot 0 absent, slots 1 and 2 hold the devices.
    let i2c = run(&rom, 0x2a).expect("the I2C devices");
    assert_eq!(i2c[8], 0b110);
    assert_eq!(u32_at(&i2c, 0x10), 0);
    assert_eq!(u32_at(&i2c, 0x20), 0x4e);
    assert_eq!(i2c[0x20 + 5], 1);
    assert_eq!(i2c[0x30 + 5], 2);
}

#[test]
fn i2c_devices_refuse_an_entry_too_narrow_to_hold_an_address() {
    assert!(run(&image(1, &[], &[]), 0x2a).is_none());
    let buf = run(&image(2, &[], &[]), 0x2a).expect("a two-byte entry");
    assert_eq!(u32_at(&buf, 0x10), 0x4e);
    assert_eq!(buf[8], 1);
}

#[test]
fn pwr_equation_refuses_a_type_it_has_no_layout_for() {
    let with = |ty: u8| {
        image(
            1,
            &[(0x40, 0x400), (0x6c, 0x600)],
            &[
                (0x400, &[0x20, 4, 25, 1][..]),
                (0x404, &[ty][..]),
                (0x600, &[0x20, 4][..]),
            ],
        )
    };
    assert!(run(&with(0x05), 0x26).is_some());
    assert!(run(&with(0xfe), 0x26).is_none());
}

#[test]
fn pwr_sensor_refuses_a_type_it_has_no_layout_for() {
    let with = |ty: u8| {
        image(
            1,
            &[(0x28, 0x400)],
            &[(0x400, &[0x20, 4, 13, 1][..]), (0x404, &[ty][..])],
        )
    };
    assert!(run(&with(0x02), 0x27).is_some());
    assert!(run(&with(0x09), 0x27).is_none());
}

#[test]
fn pwr_device_smasks_relationship_entries_not_the_channels_they_name() {
    // [O] stock 580 super-surface on two Tesla P100-PCIE-16GB (surface 0x22de0): the
    // sub-group header carries one bit per PWR_CHRELATIONSHIP entry whose type byte is 1
    // and top = highest such entry index + 1. VBIOS 86.00.41.00.06 has chIdx 3,4,5,2,1,2,0
    // at entries 0..6 and stock writes smask 0x7f, top 7. This table's chIdx values differ
    // from the entry indices, so marking channels instead of entries would give a
    // different header (and the dependentChMask sums would not match either).
    // Table: v2.0, hs 6, es 22, n 4; ch0/ch1 type 2 over entry ranges [0,1] and [1,2];
    // ch2/ch3 type 1; relationships: entry 0 -> ch 5 (+0x1000), entry 1 -> ch 2 (-0x1000),
    // entry 2 empty (type 0).
    let mut table = vec![0x20, 6, 22, 4, 6, 3];
    let mut ch0 = vec![0u8; 22];
    ch0[0] = 0x02;
    ch0[14] = 0;
    ch0[15] = 1;
    let mut ch1 = vec![0u8; 22];
    ch1[0] = 0x02;
    ch1[14] = 1;
    ch1[15] = 2;
    let mut ch2 = vec![0u8; 22];
    ch2[0] = 0x01;
    let mut ch3 = vec![0u8; 22];
    ch3[0] = 0x01;
    table.extend_from_slice(&ch0);
    table.extend_from_slice(&ch1);
    table.extend_from_slice(&ch2);
    table.extend_from_slice(&ch3);
    // Relationships: (type, chIdx, weight FXP4.12 LE).
    table.extend_from_slice(&[1, 5, 0x00, 0x10, 0x00, 0x00]);
    table.extend_from_slice(&[1, 2, 0x00, 0xf0, 0xff, 0xff]);
    table.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    let rom = image(1, &[(0x3c, 0x400)], &[(0x400, &table)]);
    let buf = run(&rom, 0x28).expect("a PWR_DEVICE v2.0 table with relationships");
    // Sub-group header at 0x30 + 32*0x150: type-1 entries 0 and 1 -> smask 0b11 (entry
    // indices) and top 2; NOT 1<<5|1<<2 = 0x24 (the channels) and NOT top 6.
    let sub = 0x30 + 32 * 0x150;
    assert_eq!(u32_at(&buf, sub), 0x00ff_ff01);
    assert_eq!(u32_at(&buf, sub + 8), 0b11);
    assert_eq!(u32_at(&buf, sub + 4) & 0xffff, 2);
    // Entry slots keep the VBIOS position and name the channel at +4.
    assert_eq!(u32_at(&buf, sub + 0x10 + 4), 5);
    assert_eq!(u32_at(&buf, sub + 0x10 + 8), 0x1000);
    assert_eq!(u32_at(&buf, sub + 0x10 + 0x40 + 4), 2);
    assert_eq!(u32_at(&buf, sub + 0x10 + 0x40 + 8), 0xffff_f000);
    // The channels feed dependentChMask (+0x20): ch0 over entries [0,1] -> ch 5 and 2;
    // ch1 over entries [1,2] -> ch 2 (entry 2 is empty, no bit).
    assert_eq!(u32_at(&buf, 0x30 + 0x20), 0b10_0100);
    assert_eq!(u32_at(&buf, 0x30 + 0x150 + 0x20), 0b100);
}

/// Oracle report: NV_RS_P100_ORACLE=<dir> holding card-*/prom.bin and card-*/surface0-*.bin
/// (stock super-surface). Prints every group's differing bytes; asserts nothing.
#[test]
fn p100_oracle_report() {
    let Ok(dir) = std::env::var("NV_RS_P100_ORACLE") else {
        return;
    };
    let mut cards: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    cards.sort();
    for card in cards {
        let rom = std::fs::read(card.join("prom.bin")).unwrap();
        let surf_path = std::fs::read_dir(&card)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("surface0-")
            })
            .unwrap();
        let surf = std::fs::read(surf_path).unwrap();
        let bit = (0..rom.len() - 4)
            .find(|&i| &rom[i..i + 4] == b"BIT\0")
            .unwrap() as u32
            - 2;
        let vb = Vbios::new(&rom, bit, 0xf400, 0x2d500 - 0xf400).expect("BIT 'P' found");
        std::println!("== {}", card.display());
        let mut total = 0;
        for (i, g) in GROUPS.iter().enumerate() {
            let mut buf = vec![0u8; g.region as usize];
            let ok = emit(&vb, i, &mut |at, byte| buf[at as usize] = byte).is_some();
            if let Ok(out) = std::env::var("NV_RS_P100_DUMP") {
                let name = card.file_name().unwrap().to_string_lossy().into_owned();
                std::fs::create_dir_all(std::format!("{out}/{name}")).unwrap();
                std::fs::write(std::format!("{out}/{name}/{:06x}.bin", g.surface), &buf).unwrap();
            }
            let s = &surf[g.surface as usize..g.surface as usize + buf.len()];
            let d: Vec<usize> = (0..buf.len()).filter(|&k| buf[k] != s[k]).collect();
            total += d.len();
            std::println!(
                "GROUP class {:02x}: emit={} differ {} (stock nz {})",
                g.class,
                ok,
                d.len(),
                s.iter().filter(|b| **b != 0).count()
            );
            if ok {
                for &k in d.iter().take(64) {
                    std::println!("   +{:#06x}: ours {:02x} stock {:02x}", k, buf[k], s[k]);
                }
            }
        }
        std::println!("TOTAL differ {}", total);
    }
}
