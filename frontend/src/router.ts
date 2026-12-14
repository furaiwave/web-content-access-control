import { createRouter, createWebHistory } from 'vue-router'
import { token } from './session'
import Check from './views/Check.vue'
import Dashboard from './views/Dashboard.vue'
import Groups from './views/Groups.vue'
import Login from './views/Login.vue'
import Logs from './views/Logs.vue'
import Rules from './views/Rules.vue'

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', component: Dashboard },
    { path: '/rules', component: Rules },
    { path: '/groups', component: Groups },
    { path: '/check', component: Check },
    { path: '/logs', component: Logs },
    { path: '/login', component: Login },
    { path: '/:path(.*)*', redirect: '/' },
  ],
})

router.beforeEach((to) => {
  if (!token.value && to.path !== '/login') return '/login'
})
