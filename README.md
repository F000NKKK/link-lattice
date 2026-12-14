# Link Lattice

Typed link-layer protocols and replaceable frame I/O backends.

Initial implementation: canonical MAC model and Ethernet II borrowed, mutable and owned frame views. The pure model and Ethernet codec have no external dependencies. The Darwin backend exposes MAC observation and mutation for existing interfaces; privileged validation is pending. VLAN, ARP and native frame I/O remain planned.

[Architecture](ARCHITECTURE.md) · [Русский](README.ru.md)
