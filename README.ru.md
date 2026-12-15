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
| VLAN / QinQ | Разбор вложенных тегов без копирования |
| Нативные MAC-операции | Linux, Darwin, Windows |

Модель и Ethernet-кодек не требуют внешних зависимостей. Windows разделяет настройку свойства драйвера и явный перезапуск с проверкой. Привилегированная проверка не завершена; ARP и нативный кадровый I/O остаются в планах.

## 🧩 Архитектура

Модель и кодек независимы от платформенных провайдеров. Фасад объединяет слои без обязательного исполнителя.

## 🎓 Использование

`link_lattice::ethernet::EthernetFrameRef::parse(&bytes)` разбирает кадр, `encapsulated()` предоставляет внутренний EtherType, теги VLAN и заимствованную нагрузку.
`EthernetFrame::from_owner(owner)` сохраняет исходного владельца памяти без
преобразования в `Vec`. `view()` и `view_mut()` заимствуют кадр,
`destination_bytes()` и `source_bytes()` — исходные поля MAC-адресов.

## 🛠️ Разработка

```sh
cargo check --workspace
cargo test --workspace
```

Матрица поддерживаемых фич описана в архитектуре и CI репозитория.
