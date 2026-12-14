# Link Lattice

Typed link-layer protocols and replaceable frame I/O backends.

Initial implementation: canonical MAC model and Ethernet II borrowed, mutable and owned frame views. The pure model and Ethernet codec have no external dependencies. Linux, Darwin and Windows expose native MAC observation and driver-supported mutation for existing interfaces. Windows stages the driver property and explicitly restarts/verifies the adapter. Privileged validation is pending. VLAN, ARP and native frame I/O remain planned.

[Architecture](ARCHITECTURE.md) · [Русский](README.ru.md)
