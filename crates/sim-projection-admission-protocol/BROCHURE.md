# sim-projection-admission-protocol

In one line: Bind each message between a projection producer and its parent to the admission attempt they share.

## What it gives you

The crate defines the messages a parent and child exchange while establishing a projection session. The parent's offer identifies the implementation, the complete set of inputs, the expected capture and the selected policies. The child can report the composition it observes from its loaded factory through a visitor. The protocol carries content identities across the exchange so both sides can compare the offered and observed inputs.

## Why you will be glad

A caller can inspect which admission phase the session reached. The message types distinguish the initial offer, acknowledgement and activation. Operation statements carry sequence and operation identities, which lets the reader check that a reply belongs to the request it sent. An ambiguous transport result has its own terminal state.

## Where it fits

Use these types at the boundary between the parent admission service and the child projection implementation. The caller supplies the admission channel and the factory observation. Parent authorization, platform confinement and execution belong to their respective owners.
