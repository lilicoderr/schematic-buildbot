//! The live half of [`crate::survey`]: wait for the chunks, then read the blocks from them.

use crate::builder::PlayClient;
use crate::nav::Cell;
use crate::survey::{self, Area, Props, Survey};
use crate::tr;
use crate::world::BlockPos;
use std::io;
use std::time::{Duration, Instant};

/// How long the server may take to send the chunks around the site.
pub const CHUNK_WAIT: Duration = Duration::from_secs(20);

/// Name and properties of the block the server shows at `p`; `None` while unknown.
pub fn block_at(bot: &PlayClient, p: BlockPos) -> Option<(String, Props)> {
    let id = bot.chunks.state(p)?;
    // a state id outside the release's table is reported as an unknown (so non-natural) block
    let known = crate::verify::decode(bot.ver.tables, id);
    Some(known.map_or_else(|| (format!("state_{id}"), Props::new()), |(n, p)| (n.to_string(), p)))
}

/// Pump packets until every chunk column in `columns` is loaded; false when `limit` passes first.
pub fn wait_for_chunks(bot: &mut PlayClient, columns: &[(i32, i32)], limit: Duration) -> io::Result<bool> {
    let end = Instant::now() + limit;
    loop {
        let missing = columns.iter().any(|&(x, z)| !bot.chunks.is_loaded(x * 16, z * 16));
        if !missing || bot.kicked.is_some() || Instant::now() >= end {
            return Ok(!missing);
        }
        bot.pump_once()?;
    }
}

/// Survey `area` as the server shows it now.
pub fn check(bot: &mut PlayClient, area: &Area, limit: Duration) -> io::Result<Survey> {
    check_where(bot, area, limit, &|_, _| true)
}

/// [`check`] of the columns (x, z) `mine` accepts only: one bot's share of a cooperative build.
pub fn check_where(bot: &mut PlayClient, area: &Area, limit: Duration, mine: &dyn Fn(i32, i32) -> bool) -> io::Result<Survey> {
    // a chunk counts when any of its columns is ours
    let wanted = |cx: i32, cz: i32| (0..16).any(|x| (0..16).any(|z| mine(cx * 16 + x, cz * 16 + z)));
    let columns: Vec<(i32, i32)> = area.chunks().into_iter().filter(|&(x, z)| wanted(x, z)).collect();
    wait_for_chunks(bot, &columns, limit)?;
    // updates still on their way
    bot.idle(Duration::from_millis(300))?;
    Ok(survey::survey_where(area, &|p| block_at(bot, p), mine))
}

/// What to say when the survey stops a build.
pub fn refusal() -> String {
    tr!(
        "the site is not clear, so nothing was built.
  -> Pick another place with --origin, clear the blocks listed above, or add --force to build anyway (blocks inside the build area are then overwritten).",
        "부지가 비어 있지 않아 건축하지 않았습니다.
  -> --origin 으로 다른 곳을 고르거나 위에 나온 블록을 치우세요. 그래도 지으려면 --force 를 붙이세요 (건축 영역 안의 블록은 덮어씁니다)."
    )
}

/// Farthest a bot walks from where it joins to the start cell of an `--origin` build.
pub const MAX_ORIGIN_WALK: i32 = 128;

/// Whether a bot standing at `from` may walk to `start`, the start cell `--origin` leads to.
pub fn origin_walk(from: Cell, start: Cell, origin: (i32, i32, i32)) -> Result<(), String> {
    if from.1 != start.1 {
        return Err(tr!(
            "--origin y must be the height the bot stands at (flat ground): use --origin {},{},{}",
            "--origin 의 y 는 봇이 서 있는 높이(평지)여야 합니다: --origin {},{},{}",
            origin.0, from.1, origin.2
        ));
    }
    let distance = (from.0 - start.0).abs().max((from.2 - start.2).abs());
    if distance > MAX_ORIGIN_WALK {
        return Err(tr!(
            "--origin is {} blocks from where the bot joined (limit {}). Move the spawn point closer (/setworldspawn) or pick another origin.",
            "--origin 이 접속 위치에서 {}칸 떨어져 있습니다 (제한 {}). 스폰 지점을 옮기거나(/setworldspawn) 다른 위치를 고르세요.",
            distance, MAX_ORIGIN_WALK
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_needs_the_same_height_and_a_short_walk() {
        let o = (5, 65, 5);
        assert!(origin_walk((0, 65, 0), (128, 65, -128), o).is_ok());
        assert!(origin_walk((0, 65, 0), (129, 65, 0), o).is_err());
        assert!(origin_walk((0, 66, 0), (0, 65, 0), o).unwrap_err().contains("5,66,5"));
    }
}
