import { ref } from 'vue'
import { createRouter, createWebHistory } from 'vue-router'

export const routes = [
  { path: '/playground', key: 'app.nav.playground', component: () => import('./pages/PlaygroundPage.vue') },
  { path: '/media', key: 'app.nav.media', component: () => import('./pages/MediaPlaygroundPage.vue') },
  { path: '/keys', key: 'app.nav.keys', component: () => import('./pages/KeysPage.vue') },
  { path: '/providers', key: 'app.nav.providers', component: () => import('./pages/ProvidersPage.vue') },
  { path: '/fallback', key: 'app.nav.fallback', component: () => import('./pages/FallbackPage.vue') },
  { path: '/models', key: 'metadata.explorer', component: () => import('./pages/ModelExplorerPage.vue') },
  { path: '/analytics', key: 'app.nav.analytics', component: () => import('./pages/AnalyticsPage.vue') },
]

// Strip the invitation before routing or fetching page chunks, including on a stale deployment.
function readInvitation() {
  const url = new URL(location.href)
  const code = url.searchParams.get('join')
  if (code === null) return ''
  url.searchParams.delete('join')
  history.replaceState(history.state, '', url.pathname + url.search + url.hash)
  return code.trim()
}
export const invitation = ref(readInvitation())
export const loadFailure = ref(false)
export const router = createRouter({
  history: createWebHistory(import.meta.env.BASE_URL),
  routes: [
    ...routes,
    { path: '/providers/:id/models', component: () => import('./pages/ProviderModelsPage.vue') },
    { path: '/setup', component: () => import('./pages/SetupPage.vue') },
    { path: '/health', redirect: '/keys' },
    { path: '/:pathMatch(.*)*', redirect: '/playground' },
  ],
})
router.onError(() => { loadFailure.value = true })
router.afterEach(() => { loadFailure.value = false })
