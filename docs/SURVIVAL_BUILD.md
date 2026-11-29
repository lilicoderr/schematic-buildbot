# Building in survival (`build-bot survival-build`, 1.21.1)

`build-bot survival-build <schematic> <host:port> --chest x,y,z [...]` replays a slice plan with
items from the inventory and supply chests. `--dry-run` prints the exact item list offline.
The build starts where the bot stands, on flat clear ground; chests stand outside the footprint.

* **Checked first:** if inventory plus chests are short, the whole shortfall is listed (exit 2) and
  nothing is placed. Scaffold is one dirt (or cobblestone, with a pickaxe) per scaffold placement,
  because drops that land out of reach cannot be fetched. What is picked up is used again.
* **Restocking:** the plan is replayed offline to find the steps with a round trip to the ground,
  searched as far as the live bot searches (96 blocks). When the pockets are too full for what comes
  next, surplus stacks and unrelated items (not tools or food) go back into the supply chests.
  At such a step the bot fills up for the stretch until the next one.
* **Breaking:** only scaffold this build placed, with a face in sight (walking to a spot with a way
  back if needed), real dig time, never a fall over 3 blocks or into a liquid.
* **In sight by plan:** the survival slicer only takes scaffold down from a cell that sees one of its
  faces; a temporary click support that cannot be seen from the placing cell stays up until cleanup
  can see it. The plan is marked `stat break_in_sight`, and the strict simulator rejects a marked
  plan with a break out of sight. There is no way to break a block that is not in sight.
* **Resume:** run the same command again. A resume file of another blueprint or version is refused
  and left untouched.
* **Not covered:** potted plants and other states that need more than one item, uneven sites,
  mobs and hunger during long builds, repair of blocks changed by others.

Which of this has run against a real server: docs/PROGRESS.md.
