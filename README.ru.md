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
| ARP | Заимствованные и изменяемые Ethernet/IPv4-пакеты, запись в готовый буфер |
| Нативные MAC-операции | Linux, Darwin, Windows |
| Нативный Frame I/O | Неблокирующая передача и приём через Linux AF_PACKET с буферами вызывающего кода |

Отдельный Ethernet-кодек по-прежнему не требует внешних зависимостей. Нативные возможности описаны типами и провайдерами Cap Potentia Core 0.1.0; их наличие не гарантирует разрешение или готовность устройства. Windows разделяет настройку свойства драйвера и явный перезапуск с проверкой. Linux Frame I/O использует неблокирующий AF_PACKET и требует CAP_NET_RAW. Нативный Frame I/O для Darwin и Windows пока не реализован. Проверка передачи и приёма выполняется в CI на временном Linux-интерфейсе.

## 🧩 Архитектура

Модель и кодек независимы от платформенных провайдеров. Фасад объединяет слои без обязательного исполнителя.

## 🎓 Использование

`link_lattice::ethernet::EthernetFrameRef::parse(&bytes)` разбирает кадр, `encapsulated()` предоставляет внутренний EtherType, теги VLAN и заимствованную нагрузку.
`EthernetFrame::from_owner(owner)` сохраняет исходного владельца памяти без
преобразования в `Vec`. `view()` и `view_mut()` заимствуют кадр,
`destination_bytes()` и `source_bytes()` — исходные поля MAC-адресов.

`link_lattice::arp::ArpPacketRef::parse(&payload)` разбирает ARP-пакет,
`ArpPacketMut::parse(&mut payload)` позволяет менять его адресные поля на месте,
а `encode_packet()` записывает пакет в предоставленный буфер. Функция фасада
`link_lattice::parse_arp(&frame)` разбирает ARP внутри Ethernet/VLAN-кадра.

При включённой Linux-фиче `native::FrameSocket::open("eth0")` открывает
неблокирующий raw packet socket. Метод `open_protocol("eth0", 0x0800)` позволяет
фильтровать принимаемые кадры по EtherType на уровне ядра. `try_send(&frame)`
передаёт кадр из заимствованного буфера, а `try_receive(&mut buffer)` заполняет
буфер вызывающего кода. Перед разбором кадра необходимо проверить флаг
`truncated`.

Реализации общего трейта провайдера указывают `type Set = Capability`.
`Capability::require` возвращает типизированную ошибку, но больше не `const`.

## 🛠️ Разработка

```sh
cargo check --workspace
cargo test --workspace
```

Матрица поддерживаемых фич описана в архитектуре и CI репозитория. CI также запускает fuzz-тестирование декодеров Ethernet/VLAN и ARP.
