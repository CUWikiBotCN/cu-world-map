<script lang="ts">
import { zh } from '../strings/zh'
</script>

<header class="top">
  <div class="brand">
    <span class="mark" aria-hidden="true">▦</span>
    <div>
      <h1>{zh.app.title}</h1>
      <p>{zh.app.description}</p>
    </div>
  </div>
  <a
    class="source"
    href="https://github.com/Werewolf-Wu/cu-world-map"
    target="_blank"
    rel="noreferrer"
  >
    {zh.app.source}
  </a>
</header>

<style>
  .top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.25rem 0 1.75rem;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 0.9rem;
  }

  .mark {
    display: grid;
    place-items: center;
    width: 2.7rem;
    height: 2.7rem;
    border: 1px solid var(--border);
    border-radius: 0.8rem;
    color: var(--accent);
    background: var(--surface);
    font-size: 1.35rem;
  }

  h1 {
    margin: 0;
    font-size: clamp(1.55rem, 3vw, 2.2rem);
    letter-spacing: 0.02em;
  }

  .brand p {
    margin: 0.2rem 0 0;
    color: var(--muted);
    font-size: 0.9rem;
  }

  .source {
    flex: none;
    margin-top: 0.35rem;
    padding: 0.35rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 0.82rem;
    text-decoration: none;
  }

  .source:hover {
    border-color: var(--accent);
  }

  @media (max-width: 760px) {
    .top {
      align-items: center;
    }
  }
</style>
