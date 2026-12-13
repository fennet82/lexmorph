<script>
  let blaCount = 0;
  let blaItems = [];
</script>

<p class:bla-on={blaCount}>{blaCount}</p>
{#each blaItems as it}<i>{it}</i>{/each}

<style>
  .bla-on { color: red; }
</style>
