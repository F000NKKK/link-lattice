<div align="center">

<a id="top"></a>

# 🔗 Link Lattice

### Типизированные Ethernet-кадры и нативные контракты канального уровня

[![CI](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/F000NKKK/link-lattice/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/link-lattice.svg)](https://crates.io/crates/link-lattice)
[![Downloads](https://img.shields.io/crates/d/link-lattice.svg)](https://crates.io/crates/link-lattice)
[![docs.rs](https://docs.rs/link-lattice/badge.svg)](https://docs.rs/link-lattice/latest/link_lattice/)
[![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue.svg)](Cargo.toml)
[![MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)

🇺🇸 [English](README.md) | 🇷🇺 **Русский**

[Архитектура](ARCHITECTURE.ru.md) • [Бенчмарки](BENCHMARKS.md) • [История изменений](CHANGELOG.md) • [Крейты](crates/) • [Проверки релиза](CONTRIBUTING.md#release-verification)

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

## 💻 Фичи и платформы

| Подключение | Назначение | Идентификатор интерфейса | Наблюдение carrier |
| --- | --- | --- | --- |
| Без фич | Переносимые кодеки, модели и контракты; без нативного бэкенда | Не требуется | Нет бэкенда |
| `linux` | Управление существующим интерфейсом через rtnetlink | Индекс | Если ядро сообщило состояние |
| `macos` | Управление через ioctl Darwin | Имя | Не поддерживается |
| `windows` | IP Helper и настройка драйвера | LUID | Если драйвер сообщил состояние |

MTU, MAC и административное состояние относятся к существующему интерфейсу.
`LinkControl` отличает неизвестный carrier (`Ok(None)`) от отсутствия возможности
его наблюдать (`Unsupported`). Поддержка операции не означает, что драйвер или
права доступа позволят её выполнить. На Windows сохранение нового MAC в
драйвере и его активация с перезапуском разделены.

## 📦 Установка

Примеры ниже рассчитаны на Link Lattice 0.2.0.

Минимальная версия Rust: **1.100** (edition 2024). Для переносимых кодеков:

```toml
[dependencies]
link-lattice = "0.2.0"
```

Для нативного управления включите свою платформу. Пример для Linux:

```toml
[dependencies]
link-lattice = { version = "0.2.0", features = ["linux"] }
```

В приложении для нескольких ОС задайте фичи в соответствующих секциях
`target` манифеста Cargo. Бейджи crates.io и docs.rs покажут данные после
публикации и индексации.

## 🎓 Быстрый старт

Запишем VLAN-заголовок в свой буфер, прочитаем тег и убедимся, что полезная
нагрузка указывает на исходные байты, а не на копию.

```rust
use link_lattice::{
    ethernet::{EtherType, EthernetFrameRef, VlanTag, encode_header},
    model::MacAddress,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = MacAddress::new([2, 0, 0, 0, 0, 1]);
    let destination = MacAddress::new([2, 0, 0, 0, 0, 2]);
    let tag = VlanTag::new(EtherType::VLAN, 42).expect("known VLAN TPID");
    let mut buffer = [0; 22];
    let payload = encode_header(&mut buffer, destination, source, &[tag], EtherType::IPV4)?;
    payload.copy_from_slice(&[0x45, 0, 0, 4]);

    let frame = EthernetFrameRef::parse(&buffer)?;
    let inner = frame.encapsulated_bounded(1)?;
    assert_eq!(frame.source(), source);
    assert_eq!(inner.ether_type(), EtherType::IPV4);
    assert_eq!(inner.tags().next().unwrap().id(), 42);
    assert!(std::ptr::eq(inner.payload(), &buffer[18..]));
    Ok(())
}
```

На входе ожидается Ethernet II без преамбулы и FCS. Байты IPv4 в примере
иллюстративные: Link не проверяет внутренний IP-пакет. Для ARP см.
[пример с изменением на месте](crates/link-lattice-arp/README.md#quick-start).
Для управления интерфейсом см.
[переносимый контракт с проверкой возможностей](crates/link-lattice-platform/README.md#quick-start).

## Границы ответственности

Link разбирает кадры и предоставляет канальные атрибуты. Он не захватывает и
не передаёт кадры, не создаёт виртуальные интерфейсы, не ведёт таблицу соседей
и не изменяет маршруты. Эти задачи остаются в Tunnel и Net. Владельцем памяти
может быть буфер из Materia или Async Lattice, но в графе обычной сборки Link
эти библиотеки не нужны.

## 🧩 Крейты

| Крейты | Ответственность |
| --- | --- |
| [link-lattice](crates/link-lattice/README.md) | Публичный фасад и выбор фич |
| [link-lattice-core](crates/link-lattice-core/README.md) | Канонический MAC-адрес и базовые типы |
| [link-lattice-model](crates/link-lattice-model/README.md) | Переэкспорт типов Core для протокольного слоя |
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
python3 scripts/check_packages.py
```

CI проверяет Linux, macOS и Windows, а также Miri, fuzzing и упаковку.
[Бенчмарки](BENCHMARKS.md) измеряют разбор в памяти, а не скорость сети.

## 📄 Лицензия

[MPL-2.0](LICENSE).
