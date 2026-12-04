# Design Brief — Hi-Fi Desktop Vacuum-Tube DAC & Amp

- **Units:** Millimeters (`mm`), Z-up.
- **Aesthetic:** Dieter Rams meets modern CNC boutique audio — matte obsidian aluminum deck, machined warm brass hardware, brushed copper power transformer housing, and dual glowing amber glass vacuum tubes protected by brass roll-bar cages.
- **Modular Assembly:**
  1. `chassis` (`parts/chassis.forma`): CNC-beveled deck with recessed front VU meter bay, top heat-vent slots, and recessed tube mounting wells.
  2. `feet` (`parts/feet.forma`): 4 stepped brass isolation feet grounded at `z = 0`.
  3. `transformer` (`parts/transformer.forma`): Rear copper-clad power transformer block with cooling ribs and top cap.
  4. `tube_collars` & `tubes` & `tube_cages` (`parts/tubes.forma`): Dual brass socket collars, lathe-revolved contoured vacuum tubes with exhaust tips, and protective `arc_tube` brass roll cages.
  5. `volume_knob` & `front_hardware` (`parts/controls.forma`): Ribbed rotary volume dial, stepped brass selector knob, front 6.35mm headphone jack bezel, and illuminated VU meter frame.
- **Constraints:** Every part strictly watertight (`WT=ok NM=0 B=0`).
