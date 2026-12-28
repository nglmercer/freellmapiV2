import { createApp } from 'vue'
import App from './App.vue'
import { router } from './router'
import 'virtual:windrust.css'
import './style.css'

createApp(App).use(router).mount('#app')
