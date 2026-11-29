export const copy = {
  en: {
    brand: 'Izvod', language: 'Language', theme: 'Appearance', light: 'Light', dark: 'Dark', system: 'System',
    signIn: 'Sign in', signingIn: 'Signing in…', password: 'Owner password', signOut: 'Sign out',
    welcome: 'Open your editorial workspace.', passwordHelp: 'Set or replace your password with',
    show: 'Show password', hide: 'Hide password', invalid: 'Incorrect owner password.',
    limited: 'Too many attempts. Wait a moment and try again.', unavailable: 'Could not reach the workspace.',
    retry: 'Try again', loading: 'Opening workspace…', channels: 'Channels', channel: 'Channel', topic: 'Topic',
    empty: 'No channels yet', emptyHelp: 'Create a channel to start collecting material on a topic.',
    createChannel: 'Create channel', editChannel: 'Edit channel', channelName: 'Channel name',
    save: 'Save', saving: 'Saving…', cancel: 'Cancel',
    checkList: 'Check channel list',
    invalidName: 'Use 1 to 120 characters for the channel name.',
    invalidTopic: 'Use 1 to 2,000 characters for the topic.',
    invalidChannel: 'The server rejected the name or topic. Check both fields.',
    saveFailed: 'Could not confirm the save. Reload the list to check before trying again.',
    photo: 'The pressroom of the New York Herald', credit: 'Library of Congress',
  },
  ru: {
    brand: 'Извод', language: 'Язык', theme: 'Оформление', light: 'Светлое', dark: 'Тёмное', system: 'Системное',
    signIn: 'Войти', signingIn: 'Вход…', password: 'Пароль владельца', signOut: 'Выйти',
    welcome: 'Вход в редакцию', passwordHelp: 'Задать или изменить пароль можно командой',
    show: 'Показать пароль', hide: 'Скрыть пароль', invalid: 'Неверный пароль владельца.',
    limited: 'Слишком много попыток. Подождите немного и повторите вход.', unavailable: 'Не удалось открыть редакцию.',
    retry: 'Повторить', loading: 'Открываем редакцию…', channels: 'Каналы', channel: 'Канал', topic: 'Тематика',
    empty: 'Каналов пока нет', emptyHelp: 'Создайте канал, чтобы начать собирать материалы по теме.',
    createChannel: 'Создать канал', editChannel: 'Изменить канал', channelName: 'Название канала',
    save: 'Сохранить', saving: 'Сохраняем…', cancel: 'Отмена',
    checkList: 'Проверить список каналов',
    invalidName: 'Введите название длиной от 1 до 120 символов.',
    invalidTopic: 'Опишите тематику канала в пределах 2000 символов.',
    invalidChannel: 'Сервер отклонил название или тематику. Проверьте оба поля.',
    saveFailed: 'Не удалось подтвердить сохранение. Обновите список перед повторной попыткой.',
    photo: 'Печатный цех газеты New York Herald', credit: 'Библиотека Конгресса',
  },
}

export type Language = keyof typeof copy
export type Messages = typeof copy.en
