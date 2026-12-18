<div align="center">

<a id="top"></a>

# 🔗 Link Lattice

### Типизированные Ethernet-кадры и нативные контракты канального уровня

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024-orange.svg)](Cargo.toml)

🇺🇸 [English](README.md) | 🇷🇺 **Русский**

[Архитектура](ARCHITECTURE.md) • [Исходники](crates/) • [Разработка](#-разработка)

</div>

---

## 📖 Обзор

Типизированные протоколы канального уровня и заменяемые провайдеры.

| Возможность | Текущая реализация |
|---|---|
| MAC-адреса | Общая типизированная модель |
| Ethernet II | Заимствованные, изменяемые и владеющие представления |
| VLAN / QinQ | Разбор вложенных тегов и запись заголовка без копирования нагрузки |
| ARP | Заимствованные, изменяемые и владеющие Ethernet/IPv4-пакеты, запись в готовый буфер |
| Нативное управление интерфейсом | MAC, MTU и административное состояние в Linux, Darwin и Windows; чтение carrier в Linux и Windows |

Отдельный Ethernet-кодек по-прежнему не требует внешних зависимостей. Нативные возможности описаны типами и провайдерами Cap Potentia Core 0.1.0; их наличие не гарантирует разрешение или готовность устройства. Windows разделяет настройку свойства драйвера и явный перезапуск с проверкой. Linux предоставляет синхронное управление через rtnetlink: `RouteSocket::mtu`, `admin_up`, `carrier_up`, `set_mtu`, `set_mac_address` и `set_admin_up` читают или проверяют фактическое состояние интерфейса. Linux отдельно сообщает carrier через `IFLA_CARRIER`, Windows читает IP Helper `MediaConnectState`; `None` означает, что ядро, ОС или драйвер не предоставили известное состояние. Это операции плоскости управления, а не передача пакетов. Приём и передача пакетов и кадров TUN/TAP относятся к [Tunnel Lattice](https://github.com/F000NKKK/tunnel-lattice), а не к Link.

## 🧩 Архитектура

Модель и кодек независимы от платформенных провайдеров. Фасад объединяет слои без обязательного исполнителя.

Общий контракт `link_lattice::platform::LinkControl` описывает чтение MAC, MTU, административное состояние и наблюдение carrier. Возможности используют Cap Potentia. Прямой импорт `link_lattice_model::Capability` переехал в `link_lattice_platform`; экспорт фасада сохранён.

## 🎓 Использование

[Быстрый старт: собрать VLAN-кадр и прочитать его без копирования](crates/link-lattice/README.md#quick-start).

`link_lattice::ethernet::EthernetFrameRef::parse(&bytes)` разбирает кадр, `encapsulated()` предоставляет внутренний EtherType, теги VLAN и заимствованную нагрузку.
`EthernetFrame::from_owner(owner)` сохраняет исходного владельца памяти без
преобразования в `Vec`. `view()` и `view_mut()` заимствуют кадр,
`destination_bytes()` и `source_bytes()` — исходные поля MAC-адресов.

`link_lattice::arp::ArpPacketRef::parse(&payload)` разбирает ARP-пакет,
`ArpPacketMut::parse(&mut payload)` позволяет менять его адресные поля на месте,
а `encode_packet()` записывает пакет в предоставленный буфер.
`ArpPacket::from_owner(owner)` сохраняет исходного владельца байтов и заполнение;
`view()` и `view_mut()` проверяют текущий заимствованный срез, а `into_owner()`
возвращает исходного владельца. Функция фасада
`link_lattice::parse_arp(&frame)` разбирает ARP внутри Ethernet/VLAN-кадра.
`EthernetFrameMut::encapsulated_mut()` даёт проверенный изменяемый доступ к TCI
тегов и внутренней нагрузке; `encapsulated_mut_bounded()` ограничивает глубину
тегов. `link_lattice::parse_arp_mut(&mut frame)` позволяет изменять ARP внутри
Ethernet/VLAN/QinQ без перемещения пакета.

Кодеки Link принимают байты Ethernet-кадра или исходного владельца памяти
из TAP-устройства Tunnel. Link не открывает пакетные сокеты и не отправляет
кадры.

Реализации общего трейта провайдера указывают `type Set = Capability`.
`Capability::require` возвращает типизированную ошибку, но больше не `const`.

## 🛠️ Разработка

```sh
cargo check --workspace
cargo test --workspace
```

Матрица поддерживаемых фич описана в архитектуре и CI репозитория. CI также запускает fuzz-тестирование декодеров Ethernet/VLAN и ARP.
