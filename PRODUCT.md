# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

Designer is a native Windows desktop application (Rust, GPUI, Vello). The
schema has no desktop value; `web` stands for "not a mobile platform".

## Users

Interface designers who already work with Figma or similar editors. They
expect density, keyboard shortcuts and controls where they usually are.
(Confirmed by the user, 2026-12-21.)

## Product Purpose

Design screens locally: vector shapes, text, images, auto layout, components
and styles, with keyframe animation and interactive states in the same
document. Designing screens is the main job of the workspace; animation
appears when it is asked for. (Confirmed by the user, 2026-12-21.)

## Positioning

A local, open source native editor whose open document can be read and edited
by agents over MCP with the same transactions and undo history as the
interface.

## Operating Context

Long desktop sessions on Windows. Documents are local `.dsg` files. The
interface is in Spanish; repository documentation is in English.

## Capabilities and Constraints

- Sections today: documents, design, preview, import and preferences.
- Tools today: move, frame, rectangle, ellipse, text, pen and image.
- One selected layer at a time; flat color fills only. See
  `replica/features.csv` for the current state.
- Action buttons are icons with a tooltip; names and values are text.
- No cloud, collaboration, code generation or animation export in scope.

## Brand Commitments

- Light and dark themes are both required.
- The logo, the violet accent and the panel positions may change in a
  redesign: they were offered as commitments and not chosen.

## Evidence on Hand

Real interface captures in `replica/clone-screens/`. There are no customers,
testimonials or usage figures; do not invent them.

## Accessibility & Inclusion

Text contrast of at least 4.5:1 and focus indicators of at least 3:1 in both
themes, enforced by tests. Keyboard navigation and an AccessKit tree exist;
screen reader speech has not been checked.
