use crate::{
    FOURCC_CNAM as C, FOURCC_EDID as E, FOURCC_GNAM as G, FOURCC_LNAM as L, FOURCC_ONAM as O,
};
use ck_format::FourCc;

const FULL: u8 = 1;
const BASIC: u8 = 2;
const NO_GNAM: u8 = 4;
const GNAM_ONLY: u8 = 8;
const CNAM_ONLY: u8 = 16;

const LAYOUTS: [(u16, u8); 70] = [
    (35, FULL),
    (37, FULL),
    (39, FULL),
    (40, FULL | NO_GNAM),
    (44, FULL),
    (45, FULL),
    (53, FULL),
    (54, FULL),
    (55, FULL | BASIC),
    (56, FULL),
    (57, FULL | BASIC),
    (58, FULL | BASIC),
    (59, FULL | BASIC),
    (60, BASIC),
    (62, FULL),
    (63, FULL),
    (64, FULL | BASIC),
    (66, FULL),
    (67, FULL | BASIC),
    (70, FULL | BASIC),
    (71, FULL | BASIC),
    (72, FULL),
    (74, FULL),
    (75, FULL),
    (76, FULL | BASIC),
    (77, FULL),
    (78, FULL),
    (80, FULL),
    (82, FULL),
    (83, FULL | GNAM_ONLY),
    (84, FULL | BASIC),
    (86, FULL),
    (89, FULL),
    (90, FULL),
    (92, BASIC),
    (93, FULL),
    (94, FULL),
    (95, FULL | BASIC),
    (96, FULL),
    (97, FULL | BASIC),
    (98, FULL | BASIC),
    (99, FULL),
    (100, FULL),
    (101, FULL | BASIC),
    (102, FULL | BASIC),
    (103, FULL | BASIC),
    (105, FULL | BASIC),
    (106, FULL | BASIC),
    (107, FULL),
    (108, FULL),
    (109, FULL | BASIC),
    (110, FULL),
    (111, FULL | BASIC),
    (112, FULL | BASIC),
    (113, FULL),
    (115, FULL | BASIC),
    (116, FULL | BASIC),
    (118, FULL | BASIC),
    (119, FULL | BASIC | GNAM_ONLY),
    (120, FULL | BASIC),
    (121, FULL),
    (122, FULL | BASIC),
    (123, FULL | BASIC),
    (124, FULL | BASIC),
    (125, FULL | BASIC),
    (126, FULL | BASIC),
    (127, FULL | BASIC),
    (128, FULL | BASIC),
    (129, FULL | BASIC),
    (130, FULL | BASIC | CNAM_ONLY),
];

pub(crate) const VERSIONS: [u16; 71] = {
    let mut versions = [131; 71];
    let mut index = 0;
    while index < LAYOUTS.len() {
        versions[index] = LAYOUTS[index].0;
        index += 1;
    }
    versions
};

pub(crate) fn observed(version: u16, tags: &[FourCc]) -> bool {
    let mask = match tags {
        [E, C, G, O, L] => FULL,
        [E, C] => BASIC,
        [E, C, O, L] => NO_GNAM,
        [E, C, G] => GNAM_ONLY,
        [C] => CNAM_ONLY,
        _ => return false,
    };
    LAYOUTS
        .binary_search_by_key(&version, |p| p.0)
        .is_ok_and(|i| LAYOUTS[i].1 & mask != 0)
}
