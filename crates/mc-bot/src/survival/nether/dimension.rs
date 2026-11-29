//! Which dimension the bot is in, from the 1.21.1 login and respawn packets
//! (docs/RE/nether.md).

use mc_proto::buf::PacketBuf;

pub const PROTOCOL: i32 = 767;
/// Clientbound play `respawn` in protocol 767.
pub const CB_RESPAWN: i32 = 71;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dim {
    Overworld,
    Nether,
    End,
    /// A datapack dimension; the bot does nothing there.
    Other,
}

impl Dim {
    pub fn from_key(key: &str) -> Dim {
        match key {
            "minecraft:overworld" => Dim::Overworld,
            "minecraft:the_nether" => Dim::Nether,
            "minecraft:the_end" => Dim::End,
            _ => Dim::Other,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Dim::Overworld => "overworld",
            Dim::Nether => "nether",
            Dim::End => "end",
            Dim::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<Dim> {
        [Dim::Overworld, Dim::Nether, Dim::End, Dim::Other].into_iter().find(|d| d.name() == s)
    }
}

/// The head of the common spawn info: dimension type id, then the dimension's key. The rest
/// (seed hash, game mode, ...) is not needed and left unread.
fn spawn_dimension(b: &mut PacketBuf) -> Option<Dim> {
    b.read_varint().ok()?;
    Some(Dim::from_key(&b.read_string().ok()?))
}

pub fn parse_respawn(b: &mut PacketBuf) -> Option<Dim> {
    spawn_dimension(b)
}

/// login: entity id, hardcore, dimension list, three VarInts, three bools, spawn info.
pub fn parse_login(b: &mut PacketBuf) -> Option<Dim> {
    b.read_i32().ok()?;
    b.read_bool().ok()?;
    let n = b.read_varint().ok().filter(|n| (0..=1024).contains(n))?;
    for _ in 0..n {
        b.read_string().ok()?;
    }
    for _ in 0..3 {
        b.read_varint().ok()?;
    }
    for _ in 0..3 {
        b.read_bool().ok()?;
    }
    spawn_dimension(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(b: &mut PacketBuf, s: &str) {
        b.write_varint(s.len() as i32);
        s.bytes().for_each(|c| b.write_u8(c));
    }

    #[test]
    fn respawn_and_login_name_the_dimension() {
        let mut r = PacketBuf::new();
        r.write_varint(3);
        string(&mut r, "minecraft:the_nether");
        r.write_i64(5);
        assert_eq!(parse_respawn(&mut PacketBuf::from_vec(r.into_vec())), Some(Dim::Nether));

        let mut l = PacketBuf::new();
        l.write_i32(7);
        l.write_bool(false);
        l.write_varint(1);
        string(&mut l, "minecraft:overworld");
        [20, 10, 10].iter().for_each(|&v| l.write_varint(v));
        (0..3).for_each(|_| l.write_bool(false));
        l.write_varint(0);
        string(&mut l, "minecraft:overworld");
        assert_eq!(parse_login(&mut PacketBuf::from_vec(l.into_vec())), Some(Dim::Overworld));
        assert_eq!(parse_respawn(&mut PacketBuf::from_vec(vec![1])), None);
    }
}
