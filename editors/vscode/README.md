# Protobench for VS Code

An Arduino Uno and the circuit around it, simulated in 3D beside the code.

- **The bench beside the code.** Open a sketch, or a program in C, that has a
  Protobench project beside it, and press the board in the title of the editor.
  Turn the bench around, press its buttons, flip its switches.
- **Build and run on save.** The program is compiled when it is saved, and the
  board is turned on again with it. What the compiler complains of is marked on
  its line.
- **Serial in a terminal.** What the board says, and what you type to it.
- **Scenarios in the Test Explorer.** Each `tests/*.yaml` of a project says
  what a person does on the bench and what must then be true. One that fails
  says what was seen, on the line that expected something else.

The bench works by itself and offline. To compile and to try the scenarios it
takes the `protobench` command, on the path or where the setting
`protobench.command` says. `protobench doctor --fix` gets a compiler.

The bench here follows the files. A circuit is changed in the window of
Protobench, on a computer or in a browser, or in the text of the project.

It sends nothing anywhere. There is no telemetry, and the page of the bench is
not allowed to reach any network.
