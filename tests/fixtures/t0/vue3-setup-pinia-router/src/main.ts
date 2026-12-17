import { createPinia } from "pinia";
import { createApp } from "vue";
import { createMemoryHistory, createRouter } from "vue-router";
import App from "./App.vue";

const router = createRouter({
  history: createMemoryHistory(),
  routes: [{ path: "/", component: App }],
});

const app = createApp(App);
app.use(createPinia());
app.use(router);
app.mount("#app");
