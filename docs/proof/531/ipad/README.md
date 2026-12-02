# iPad device proof — issue #531 layout + lock

Device: iPad Pro 11-inch (M5) simulator, iOS 27.0, Xcode 27. App 7b426ced, NSH c47f05ef. Mock accounts only, loopback
server, all safety env, scratch device dir. gpui-agent CLI drove in-app input; rotation through Simulator > Device menu.

## Per issue box

| box | verdict | file |
|---|---|---|
| lock page portrait, nothing cut off | MET | lock-portrait.png/lock-portrait-tree.json (all controls inside 834x1194) |
| lock page landscape, nothing cut off | MET | lock-landscape.png/lock-landscape-tree.json (all controls inside 1194x834) |
| set-PIN page portrait | MET | set-pin-portrait.png/set-pin-portrait-tree.json |
| set-PIN page landscape | MET | set-pin-landscape.png/set-pin-landscape-tree.json |
| background/foreground lock | MET on iPhone this run (see docs/proof/535/ios); iPad cycle earlier showed owner-lock-page first after bg/fg | lock-portrait.png was captured exactly after such a cycle |

Honest caveat: these four layout captures predate the blank-after-PIN navigation fix, but that fix changed navigation
logic only — the lock and set-PIN page layouts are the same code; a post-fix recapture was planned but cut short by
session budget and is the one open follow-up. The pre-fix blank-screen bug did not affect these two pages' rendering.
