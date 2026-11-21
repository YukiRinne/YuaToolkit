import { createApp } from 'vue'
import { createPinia } from 'pinia'
import {
  create,
  NButton,
  NConfigProvider,
  NDialogProvider,
  NDropdown,
  NEmpty,
  NInput,
  NMessageProvider,
  NSpin,
} from 'naive-ui'
import App from './App.vue'
import './styles/global.css'

const app = createApp(App)
const naive = create({
  components: [
    NConfigProvider,
    NMessageProvider,
    NDialogProvider,
    NInput,
    NButton,
    NDropdown,
    NSpin,
    NEmpty,
  ],
})

app.use(createPinia())
app.use(naive)

app.mount('#app')
