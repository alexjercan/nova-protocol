# Align Sandbox Editor camera with the Hull viewer

- STATUS: CLOSED
- PRIORITY: 15
- TAGS: v0.19.0

## Delivery
Compare the Sandbox Editor, Hull and other camera bindings. Move Sandbox Editor orbit to RMB; remove its MMB orbit and RMB free-look. Leave other viewers unchanged. Resolve selection, editing and pan conflicts without widening scope. Update control hints and docs.

## Done when
RMB orbits in the Sandbox Editor, the old gestures no longer orbit or free-look, and selection, editing and pan still work.

## Outcome

Local commits `599f6b66b` (camera) and `018742e68` (example) deliver it. The
owner approved it. Real-input runs before and after showed RMB orbit and the
same stage-menu Add distance. The `editor_viewport` example ran all 77 steps
and 31 tests passed.
