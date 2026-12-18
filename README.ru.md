<div align="center">

<a id="top"></a>

# 🔗 Link Lattice

### Типизированные Ethernet-кадры и нативные контракты канального уровня

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2024-orange.svg)](Cargo.toml)

🇺🇸 [English](README.md) | 🇷🇺 **Русский**

[Архитектура](ARCHITECTURE.ru.md) • [Бенчмарки](BENCHMARKS.md) • [История изменений](CHANGELOG.md) • [Крейты](crates/)

</div>

---

## 📖 Обзор

Link Lattice обрабатывает канальные кадры и предоставляет типизированное
управление существующими интерфейсами. Кодеки не открывают сокеты и не запускают
рантайм. [Tunnel Lattice](https://github.com/F000NKKK/tunnel-lattice) владеет
приёмом и отправкой TUN/TAP, [Net Lattice](https://github.com/F000NKKK/net-lattice)
владеет инвентаризацией, IP-адресами и маршрутами.

## 🌟 Возможности

- Ethernet II, VLAN и QinQ: заимствование полезной нагрузки, ограничение числа
  тегов при разборе, запись заголовка в буфер вызывающего кода.
- ARP Ethernet/IPv4: чтение, кодирование и изменение на месте.
- `EthernetFrame::from_owner` и `ArpPacket::from_owner` сохраняют исходного
  владельца памяти. Совместимость с Materia и Async Lattice 0.5 проверяется
  отдельной интеграцией; кодеки не зависят от этих пакетов.
- `LinkControl` разделяет административное состояние и carrier. Возможности
  реализованы через Cap Potentia Core 0.1.0 и не гарантируют права доступа.

## 💻 Поддерживаемые платформы

| Фича фасада | Бэкенд | Наблюдение carrier |
| --- | --- | --- |
| `linux` | Linux, rtnetlink | Да, если ядро сообщило состояние |
| `macos` | Darwin, ioctl | Не поддерживается |
| `windows` | Windows, IP Helper | Да, если драйвер сообщил состояние |

По умолчанию нативный бэкенд не выбирается. На Windows сохранение нового MAC
в драйвере и его активация с перезапуском разделены.

## 📦 Установка

Для релиза 0.1.0. Минимальный Rust: **1.100**.

```toml
[dependencies]
link-lattice = "0.1.0"
```

## 🎓 Быстрый старт

[Пример VLAN без копирования](crates/link-lattice/README.md#quick-start)
собирается и запускается как doctest. Входные байты должны быть без преамбулы и
FCS. Кодек не валидирует IP-пакет внутри Ethernet.

## 🧩 Крейты

| Крейты | Ответственность |
| --- | --- |
| [link-lattice](crates/link-lattice/README.md) | Публичный фасад и выбор фич |
| [link-lattice-model](crates/link-lattice-model/README.md) | Общий тип MAC |
| [link-lattice-ethernet](crates/link-lattice-ethernet/README.md) | Представления Ethernet II/VLAN |
| [link-lattice-arp](crates/link-lattice-arp/README.md) | Кодек ARP для Ethernet/IPv4 |
| [link-lattice-platform](crates/link-lattice-platform/README.md) | Контракты LinkControl и Cap Potentia |
| [link-lattice-backend-linux](crates/link-lattice-backend-linux/README.md) | Управление через rtnetlink |
| [link-lattice-backend-darwin](crates/link-lattice-backend-darwin/README.md) | Интерфейсные ioctl Darwin |
| [link-lattice-backend-windows](crates/link-lattice-backend-windows/README.md) | IP Helper и настройка драйвера Windows |

## 🧪 Проверки

```sh
cargo generate-lockfile
cargo fmt --all --check
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo package --locked --workspace --all-features
```

CI проверяет Linux, macOS и Windows, а также Miri, fuzzing и упаковку.
[Бенчмарки](BENCHMARKS.md) измеряют разбор в памяти, а не скорость сети.

## 📄 Лицензия

[MPL-2.0](LICENSE).
