import { defineConfig, loadEnv } from 'vite'
import react from '@vitejs/plugin-react'
import tailwind from '@tailwindcss/vite'

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, '..', 'IZVOD_PORT')
  return {
    plugins: [react(), tailwind()],
    build: { license: { fileName: 'assets/licenses.txt' } },
    server: { proxy: { '/api': `http://127.0.0.1:${env.IZVOD_PORT || '3000'}` } },
  }
})
