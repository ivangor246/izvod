export const copy = {
  en: {
    brand: 'Izvod', language: 'Language', theme: 'Appearance', light: 'Light', dark: 'Dark', system: 'System',
    signIn: 'Sign in', signingIn: 'Signing in…', password: 'Owner password', signOut: 'Sign out',
    welcome: 'Open your editorial workspace.', passwordHelp: 'Set or replace your password with',
    show: 'Show password', hide: 'Hide password', invalid: 'Incorrect owner password.',
    limited: 'Too many attempts. Wait a moment and try again.', unavailable: 'Could not reach the workspace.',
    retry: 'Try again', loading: 'Opening workspace…', channels: 'Channels', channel: 'Channel', topic: 'Topic',
    empty: 'No channels yet', emptyHelp: 'Channels you create through the owner API will appear here.',
    photo: 'The pressroom of the New York Herald', credit: 'Library of Congress',
  },
  ru: {
    brand: 'Извод', language: 'Язык', theme: 'Оформление', light: 'Светлое', dark: 'Тёмное', system: 'Системное',
    signIn: 'Войти', signingIn: 'Вход…', password: 'Пароль владельца', signOut: 'Выйти',
    welcome: 'Вход в редакцию', passwordHelp: 'Задать или изменить пароль можно командой',
    show: 'Показать пароль', hide: 'Скрыть пароль', invalid: 'Неверный пароль владельца.',
    limited: 'Слишком много попыток. Подождите немного и повторите вход.', unavailable: 'Не удалось открыть редакцию.',
    retry: 'Повторить', loading: 'Открываем редакцию…', channels: 'Каналы', channel: 'Канал', topic: 'Тематика',
    empty: 'Каналов пока нет', emptyHelp: 'Здесь появятся каналы, созданные через API владельца.',
    photo: 'Печатный цех газеты New York Herald', credit: 'Библиотека Конгресса',
  },
}

export type Language = keyof typeof copy
export type Messages = typeof copy.en
