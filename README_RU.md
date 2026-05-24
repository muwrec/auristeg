[![English](https://img.shields.io/badge/lang-en-blue.svg)](README.md)
[![MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2021-orange.svg)](https://www.rust-lang.org)

```                                                                                   
    _   _   _   _____   _____   _____   _____   _____              
   / \ | | | | |_   _| | ____| | ____| |_   _| | ____|             
  / _ \| | | |   | |   |  _|   |  _|     | |   |  _|               
 / ___ \ |_| |   | |   | |___  | |___    | |   | |___              
/_/   \_\___/    |_|   |_____| |_____|   |_|   |_____|                                                   
```

# AuriSteg

**AuriSteg** — инструмент стеганографии для изображений на **Rust (edition 2021)**.  
Адаптивная встройка в шумные участки пикселей с шифрованием AES-256-GCM.

## Архитектура

```
auristeg/
├── crates/
│   ├── core/     # Stego engine: budget, embed, extract, crypto, trajectory
│   ├── cli/      # Консольный интерфейс (clap)
│   └── gui/      # Визуализатор битовых плоскостей (egui/eframe)
└── examples/     # Примеры изображений со встроенными сообщениями
```

- **`auristeg-core`** — платформенно-независимая библиотека. Расчёт бюджета пикселей, разреженная адаптивная встройка/извлечение, AES-256-GCM, генерация траектории, метаданные.
- **`auristeg-cli`** — консольный бинарник: embed / extract / info.
- **`auristeg-gui`** — интерактивный просмотрщик битовых плоскостей. Открыть изображение, просмотреть каналы R/G/B и битовые плоскости (0–7) с зумом и панорамированием.

## Спецификация

| Параметр             | Детали                                     |
|----------------------|--------------------------------------------|
| Модифицируемые биты  | R:LSB, G:LSB, B:LSB+bit1 (3 бита/пиксель) |
| Бюджет               | Пиксели с высокой локальной дисперсией (≥16/25 в окне 5×5) |
| Траектория           | Детерминистический PRNG-обход из пароля    |
| Встройка             | Разреженная, адаптивный шаг (1–31)         |
| Шифрование           | AES-256-GCM + случайный padding            |
| Маскировка           | Post-fluff — случайный шум в свободных пикселях |
| Пароль → ключи       | SHA-256 деривация для AES, траектории, padding, матрицы |

## Установка

```bash
git clone https://github.com/muwrec/auristeg
cd auristeg
cargo build --release
```

> `cargo build --release` собирает и CLI, и GUI.  
> Только CLI: `cargo build --release -p auristeg-cli`  
> Только GUI: `cargo build --release -p auristeg-gui`

## Использование

### CLI

```bash
# Встроить сообщение
auristeg-cli embed input.jpg output.png "пароль" -m "секретное сообщение"

# Встроить из файла
auristeg-cli embed input.jpg output.png "пароль" -f message.txt

# Извлечь сообщение
auristeg-cli extract image.png "пароль"

# Показать вместимость
auristeg-cli info image.png
```

### GUI

```bash
auristeg-gui
```

Управление:
- **Open Image** — загрузить PNG/JPG/BMP
- **Original** — оригинал
- **Ch** — канал R/G/B
- **Bit** — битовая плоскость (LSB-0 … LSB-7)
- **Scroll** — зум
- **Drag** — панорамирование

## Примеры

```bash
# Извлечь из примера
auristeg-cli extract examples/meme_stego.png "stwong_passwowd:3"
```

## Известная проблема

На UI-скриншотах и однородных изображениях алгоритм может не найти достаточно шумных пикселей, из-за чего данные попадают в плоские области — стеганография становится обнаружимой. Для наилучшего результата используйте текстурные фотографии.

## Лицензия

[MIT](LICENSE)
