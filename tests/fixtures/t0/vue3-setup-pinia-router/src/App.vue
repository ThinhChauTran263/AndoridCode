<script setup lang="ts">
import { useCounterStore } from "./stores/counter";

const store = useCounterStore();
const heading: string = "Vue3SetupPiniaRouterOK";
</script>

<template>
  <section class="vue-card">
    <h1>{{ heading }}</h1>
    <button type="button" @click="store.increment">Count: {{ store.count }}</button>
  </section>
</template>

<style scoped>
.vue-card {
  padding: 20px;
  border-radius: 12px;
  background: #f8fafc;
}
</style>
