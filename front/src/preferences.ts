import { useLayoutEffect, useState } from 'react'
import { copy, type Language } from './copy'

export type Theme = 'light' | 'dark' | 'system'

function read(key: string) {
  try { return localStorage.getItem(key) } catch { return null }
}

function save(key: string, value: string) {
  try { localStorage.setItem(key, value) } catch { /* Preferences still apply for this visit. */ }
}

export function usePreferences() {
  const [language, setLanguage] = useState<Language>(() => {
    const saved = read('izvod.language')
    if (saved === 'en' || saved === 'ru') return saved
    return navigator.language.startsWith('ru') ? 'ru' : 'en'
  })
  const [theme, setTheme] = useState<Theme>(() => {
    const saved = read('izvod.theme')
    return saved === 'light' || saved === 'dark' ? saved : 'system'
  })

  useLayoutEffect(() => {
    document.documentElement.lang = language
    document.documentElement.dataset.theme = theme
    document.title = copy[language].brand
    save('izvod.language', language)
    save('izvod.theme', theme)
  }, [language, theme])

  return { language, setLanguage, theme, setTheme, t: copy[language] }
}
