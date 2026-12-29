import { createApp } from 'vue'
import App from './App.vue'
import { router } from './router'
import 'virtual:windrust.css'
import './style.css'

const savedTheme = localStorage.getItem('theme')
const dark = savedTheme ? savedTheme === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches
document.documentElement.classList.toggle('dark', dark)

createApp(App).use(router).mount('#app')
