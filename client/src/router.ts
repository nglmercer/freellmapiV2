import { createRouter, createWebHistory } from 'vue-router'

export const router = createRouter({
  history: createWebHistory(import.meta.env.BASE_URL),
  routes: [
    { path: '/', redirect: '/playground' },
    { path: '/playground', component: () => import('./pages/PlaygroundPage.vue') },
    { path: '/media', component: () => import('./pages/MediaPlaygroundPage.vue') },
    { path: '/keys', component: () => import('./pages/KeysPage.vue') },
    { path: '/fallback', component: () => import('./pages/FallbackPage.vue') },
    { path: '/models', component: () => import('./pages/ModelExplorerPage.vue') },
    { path: '/analytics', component: () => import('./pages/AnalyticsPage.vue') },
    { path: '/providers', component: () => import('./pages/ProvidersPage.vue') },
    { path: '/providers/:id/models', component: () => import('./pages/ProviderModelsPage.vue') },
    { path: '/setup', component: () => import('./pages/SetupPage.vue') },
    { path: '/test', redirect: '/playground' },
    { path: '/health', redirect: '/keys' },
  ],
})
