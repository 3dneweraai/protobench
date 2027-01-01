# A board of your own

*Também em [português](circuit-board.pt-BR.md).*

What works on the bench can be a printed circuit board, with nobody drawing it.
The board is in the bar at the top, and in the palette (Ctrl+K) as *Circuit
board*. It takes a few seconds: Protobench places the parts, lays the copper on
two layers, looks at all of it again, and shows both sides. An assistant asks
for the same with the tool [`board`](tools/board.md).

The board stands on a real Arduino Uno as a shield does. The program is the
same, and so is every pin.

## What you save

One ZIP:

| File | What it is for |
| --- | --- |
| `<name>-gerbers.zip` | What a factory takes, as it is: do not open it, just send it |
| `front.svg`, `back.svg` | Both sides. Printed at their real size, a paper to hold your parts against |
| `kicad/` | The project of [KiCad](kicad.md), version 8 or later, with the board in it, to change anything |
| `<name>-bom-jlcpcb.csv`, `<name>-bom-pcbway.csv`, `<name>-placement.csv` | For whoever pays the factory to solder. Every part is soldered by hand otherwise |
| `READ-ME.txt`, `LEIA-ME.txt` | What to do with it all |

## Before you order

1. **Hold your parts against `front.svg`.** Modules of the same name come with
   their pins in another order, and so do some buzzers and potentiometers. This
   is the mistake that costs a board.
   Bend the four legs of an RGB LED apart: the holes for them are 2.2 mm from
   one to the next, so that there is copper enough around each.
2. *Where to order* opens a page of ours with a few factories. It sends nothing
   to them: you take them the file, and they tell you the price. Choose two
   layers, 1.6 mm and 1 oz of copper, which is what comes chosen in most.
3. Look at the picture the factory draws of the file before you pay.

A board of up to 100 × 100 mm is in the cheapest service of most factories.
Protobench keeps to that where it can, and says it when it cannot. It says no
price: that is of each factory, and delivery and taxes are often more than the
board.

## When a connection is missing

A circuit may have more than there is room for. Protobench then says which
connections are missing, from which pad to which, and **gives no file for a
factory**. What it gives is the KiCad project with the parts in place and the
rest of the copper drawn, to be ended by hand.

## Motors, relays and what else takes much

- **A supply of their own.** An Uno does not feed a motor for long. A board
  with a motor, a servo, a relay or a light strip has a terminal, `J1`, for a
  supply of 5 V, and a jumper, `JP1`. With the jumper on, the Uno feeds them, as
  on the bench. To use the terminal, take the jumper off first: **never both at
  once**.
- **About 2 A at most.** Their tracks are 0.8 mm wide. More than that needs
  wider ones, in KiCad.
- **Never the voltage of a house.** The contacts of a relay are too near to the
  rest of the board for it. No socket and no lamp of the house is ever to be
  joined to this board.

## What it does not do yet

- A board with a chip of its own in place of the Arduino.
- A board for a project on an Arduino Nano or a Mega. This one stands on an Uno.
- Parts soldered on the surface, or by the factory: all of them go through the
  board.
- A plane of copper for the ground, and what fast signals or radio need.
- A size, a shape, or a place for a part that you choose: that is done in KiCad.

## How it is known to be right

- The copper is laid by one piece of code and looked at by another, which
  shares nothing with it: it finds from the shapes alone what touches what, and
  what is too near.
- In the [CI](ci.md), KiCad 9 opens the board of every example. Its design
  rules check has to find nothing at all, not even a warning, no connection
  missing, and nothing that is not in the schematic.
- KiCad also plots each board, and a third program makes pictures of its files
  and of ours: they have to be the same.

**No board made this way has been ordered and soldered by us yet.** What is
known is what the programs above say.

The rules, in millimeters: copper 0.2 from other copper and 0.5 from the edge,
tracks of 0.3, holes of 0.4 or more with 0.2 of copper around, and 0.45 between
holes. The common factories take less than that at no extra cost.

The code is in `crates/pcb`.
