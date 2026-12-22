# Свой прокси на сервере (Relab VPN)

Одна команда ставит на сервер **3proxy 0.9.4** (HTTP и SOCKS5 с логином и паролем),
открывает порты в брандмауэре, настраивает сеть и сама проверяет прокси.

## Что нужно

Сервер (VPS) с **Ubuntu 22.04/24.04** или **Debian 12**, доступ по SSH. Подойдёт
самый простой тариф (1 ядро, 1 ГБ памяти) в стране, где работает нужный вам сервис.

## Установка

Подключитесь к серверу по SSH и выполните:

```bash
curl -fsSL https://raw.githubusercontent.com/yukko054/ClodHelper/main/server/install.sh | sudo bash
```

Скрипт всё сделает сам и в конце напечатает строку вида
`Relab VPN string (HTTP): IP:порт:логин:пароль` и вариант SOCKS5.

Скопируйте строку `Relab VPN string (HTTP)` и вставьте её в Relab VPN:
**«Прокси» → «Добавить»**. Программа проверит прокси и добавит его в пул.

Логин, пароль и порты можно задать заранее:

```bash
curl -fsSL https://raw.githubusercontent.com/yukko054/ClodHelper/main/server/install.sh | sudo bash -s -- LOGIN PASSWORD [HTTP_PORT] [SOCKS_PORT]
```

Повторный запуск безопасен: скрипт возьмёт прежние данные из `/etc/3proxy/install.state`
и покажет те же строки. Если что-то пошло не так, лог лежит в
`/var/log/relab-proxy-install.log`.
