<script>
  let helloCount = 0;
  let helloItems = [];
</script>

<p class:hello-on={helloCount}>{helloCount}</p>
{#each helloItems as it}<i>{it}</i>{/each}

<style>
  .hello-on { color: red; }
</style>
