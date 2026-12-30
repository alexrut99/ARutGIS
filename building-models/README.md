# 3D building models

Models to open in ARutGIS with View › 3D Buildings › Open 3D Building Model, or by dropping the file
on the window. They aren't part of the program.

| File | What it shows |
|---|---|
| `th-sathorn.rgisbuilding` | Sathorn around the Chong Nonsi junction, Bangkok: Mahanakhon, Empire Tower, Sathorn Square, the Robot Building and some 430 other buildings, the BTS Skytrain, roads, canals and trees |
| `th-wat-arun.rgisbuilding` | Wat Arun, Bangkok, with its halls, gallery, gate, piers, trees and the houses around it |
| `th-dgr-main.rgisbuilding` | The Department of Groundwater Resources, Bangkok |

None is a survey: each says in its `note` what is measured and what is approximate. Sources and
licences are in [ATTRIBUTION.md](../ATTRIBUTION.md).

## The file

JSON:

| Key | Value |
|---|---|
| `format` | `1` |
| `id` | a short name |
| `name`, `note` | `{"en": …, "th": …}` |
| `place` | longitude and latitude of the model's middle |
| `bearing` | the way to look at it from its front, degrees clockwise from north (optional) |
| `materials` | `[{"name": …, "color": "#RRGGBB"}, …]`, at most 256 |
| `pieces` | `[[material, bottom, top, [x, y, x, y, …]], …]`, at most 20,000 |

A piece is an upright block: the index of its material, its bottom and top, and its outline of 3 to
256 corners, in metres, `x` true east and `y` true north of the middle. No two pieces should share
space, or a tilted map can draw them in the wrong order. Cut a long curved piece, such as
a railway, into short straight lengths for the same reason: a tilted map puts two pieces in order by
a plane between them, and there is none beside a curve. Cut large
ground sheets into squares of about 65 m too.
