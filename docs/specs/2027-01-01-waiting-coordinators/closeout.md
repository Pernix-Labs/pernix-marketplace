# Closeout: Waiting coordinators

## Differences

- **R1.2 exception, abandoned dependency.** The abandoned-dependency row carries no wait command. Its line is `Its dependency was abandoned: ask the foreman to remove or replace it (<status>).` with the title last. On such an item the right action is to ask the foreman, not to record a wait. Foreman ruling, task 2 rework.
- **Character count.** The design counted the abandoned row's text without the 55-char prefix, so the instruction was cut before `ask the foreman`. The measure is prefix plus text.
