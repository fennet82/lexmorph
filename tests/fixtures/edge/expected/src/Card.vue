<template>
  <b @click="addHello" :title="helloTitle" v-for="it in helloItems">x</b>
</template>

<script>
const helloTitle = "t";
const helloItems = [];
function addHello() {}
</script>
