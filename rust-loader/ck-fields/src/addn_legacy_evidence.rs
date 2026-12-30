pub const MATRIX: &str = "72 B12:1
96 A0:1
99 B64:1
109 A0:1
111 A0:1
112 A0:2
116 A0:1
118 A0:3
119 A0:1 C16:10
120 A0:5 C16:3
122 A0:6 B28:3 B40:2 B52:1 B64:1 B76:1 B88:2 B100:1 C40:1 C52:1
124 B52:1
126 A0:4 B28:17 B40:40 B44:2 B52:8 B56:1 B64:9 B76:5 B88:6 C16:7 C20:1 C32:7 C40:1 C64:1 C88:1
127 A0:8 B44:2 B68:1 C20:1 C68:1
128 A0:19 B44:1 E0:1
129 A0:6 C68:1 D44:1
130 A0:2 B32:2 B44:8 B56:3 B68:1 C20:4 D44:4";
pub fn expected() -> std::collections::BTreeMap<(u16, char, usize), usize> {
    let mut rows = std::collections::BTreeMap::new();
    for line in MATRIX.lines() {
        let mut parts = line.split_whitespace();
        let version = parts.next().unwrap().parse().unwrap();
        for cell in parts {
            let (width, count) = cell[1..].split_once(':').unwrap();
            assert!(rows
                .insert(
                    (
                        version,
                        cell.chars().next().unwrap(),
                        width.parse().unwrap()
                    ),
                    count.parse().unwrap()
                )
                .is_none());
        }
    }
    assert_eq!(rows.values().sum::<usize>(), 226);
    rows
}
