import { createApp } from 'vue'
import App from './App.vue'
import { router } from './router'
import './style.css'

// The theme follows the system setting.
const dark = window.matchMedia('(prefers-color-scheme: dark)')
const applyTheme = () => document.documentElement.classList.toggle('dark', dark.matches)
dark.addEventListener('change', applyTheme)
applyTheme()

createApp(App).use(router).mount('#app')
