# Surface Pro 3 ACPI tables (AML only)

DSDT and SSDTs from the user's Surface Pro 3 (`acpidump` under Linux,
2026-11-06), for testing Redox's AML interpreter without the hardware.
MSDM (Windows product key) and the other non-AML tables are left out.

Replay with the acpi crate's tool (tools/aml_tester in the acpi repo):

    aml_tester --no-compile --combined dsdt.aml ssdt.aml ssdt1.aml ... ssdt7.aml

Upstream acpi (redox-6.x, 90cbe88) panics on dsdt.aml with
`todo!("Connect field")`; the vendored copy in base (vendor/acpi) loads all
9 tables.

Notable devices: NTRG0001 / PNP0C50 (N-Trig touch, HID over I2C),
INT33C2/INT33C3 (Serial-IO DesignWare I2C), MSHW00xx (Surface buttons,
power/battery), ACPI0003 (AC adapter).
