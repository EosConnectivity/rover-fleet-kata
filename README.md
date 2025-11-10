# 🛰️ Rover Fleet Kata — Telematics / IoT Engineering Challenge

Welcome to the **Rover Fleet Kata**.

This exercise simulates a fleet of **non-autonomous** rovers operating on **Mars** and reporting their position to a central **controller**! Though, for your convenience, Mars has been simplified into a 2D grid. Also, we live in an ever-changing world, where humans have been able to exceed the speed of light, and now it is possible to communicate over TCP with the rovers, and have them answer in seconds, instead of several minutes!

You are tasked with developing the **controller** (also called the *base station*), which manages one or more rovers connected over the network.

---

## Provided Materials

This repository contains:

- A **Rover client** implementation (`rover/` directory) written in **Rust**.
  - It acts as a simplified IoT device that connects to a controller and sends binary telemetry.

You do **not** need to modify the rover code.  
However, you are expected to **understand its behavior** by reading `rover/src/main.rs`.

---

## Your Task

You must implement the **Controller** component — a program capable of:

1. Accepting connections from one or more rovers.
2. Managing a **grid** (of your chosen size) where rovers move.
3. Preventing **collisions** between rovers.
4. Handling **out-of-bounds** positions and other special conditions as you see fit.
5. Sending commands to rovers to make them move or rotate.
6. Receiving and interpreting the binary telemetry they send.

You may implement the controller in **any language you prefer**.

---

## Communication Overview

The communication between a rover and the controller follows a simple TCP-based protocol.

You are told that:
- When a rover connects, it sends a **login** packet.
- It may also send **periodic heartbeat** packets.
- Every time a movement completes, the rover sends a **report** packet.

Your task is to decipher the format and meaning of these packets by inspecting the rover’s source code at  
`rover/src/main.rs`.

---

## Functional Requirements

Your **Controller** program should:

- Accept any number of simultaneous rover connections.
- Track each rover’s position and orientation on the grid.
- Prevent or handle collisions and overlapping positions.
- Handle out-of-bounds moves according to your own design.
- Provide a **user interface** for controlling and monitoring rovers:
  - This may be a **CLI** (command-line) interface, or
  - A **REST API** exposing endpoints for issuing commands and viewing rover state.
- Be well-structured, maintainable, and documented.

---

## Quality & Evaluation Criteria

| Category | Description |
|-----------|-------------|
| **Architecture & Design** | Clear modular design, scalable to many rovers |
| **Correctness & Robustness** | Handles collisions, bounds, disconnections gracefully |
| **Code Quality** | Idiomatic, readable, well-structured code |
| **Testing** | Unit and/or integration tests that cover edge cases |
| **Documentation** | Clear explanation of how to run and use the controller |

---

## Suggested Deliverables

- A new package (e.g., `server/`) containing your implementation.
- A `README.md` describing:
  - How to run the server.
  - How to launch rovers and connect them to your controller.
  - How to use your API or CLI interface.
- Optional: test reports, architectural diagrams, or notes on design decisions.

---

## Expected Time

We estimate this exercise should take around **one week** of part-time work.  
If you cannot complete every feature, focus on **clarity, maintainability, and testing** — those matter more than raw functionality.

---

## Tips

- The rover’s source code (`rover/src/main.rs`) is intentionally detailed enough for you to reverse-engineer its message format.
- You can launch multiple rover processes pointing at the same controller port to simulate a fleet.
- We encourage you to demonstrate your engineering approach — not just produce a working demo.

---

Good luck, and have fun exploring Mars! 🪐