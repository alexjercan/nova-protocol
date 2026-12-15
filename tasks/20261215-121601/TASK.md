# Prototype varied deterministic asteroid surfaces and impact craters

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## Delivered
- The approved [asteroid comparison](../../examples/playable/asteroid_surface_craters.rs) is playable and was committed locally in `93f3bb4be`. It compares current rocks with deterministic faceted silhouettes and materials, and demonstrates surface-local visual craters without changing the production collision hull.
- The [design and proof](asteroid-surface-design.html) record inspected captures, repeatability, resource costs, and prototype limits. This task did not change production or save behavior.

## Follow-up
- Port the approved visual direction as part of the [Chunky Facet overhaul](../20261215-154624/TASK.md), after the planet example is complete. Prototype crater behavior is not a decision to replace production mining or voxel carving.
- The [impact effect issue](../20261215-121606/TASK.md) is superseded by the overhaul, which owns contact-point verification.
