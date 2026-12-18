import { defineStore } from "pinia";
import { ref } from "vue";

export const useCounterStore = defineStore("counter", () => {
  const count = ref<number>(7);
  function increment(): void {
    count.value += 1;
  }
  return { count, increment };
});
