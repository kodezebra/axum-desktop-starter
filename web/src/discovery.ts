// Placeholder for the future Tauri shell entry: for now this page only
// offers a manual host address. The shell phase replaces this with mDNS
// discovery (one `list_hosts` command) and then navigates to the host.
const app = document.getElementById('app');
if (!app) throw new Error('missing #app element');

app.innerHTML = `
  <main style="font-family: sans-serif; max-width: 28rem; margin: 4rem auto; padding: 0 1rem;">
    <h1>Connect to a host</h1>
    <form id="connect">
      <label>
        Host address (IP and port)
        <input id="addr" type="text" placeholder="192.168.1.20:8899" required
               style="display:block;width:100%;margin:.5rem 0 1rem;padding:.5rem;" />
      </label>
      <button type="submit" style="padding:.5rem 1rem;">Connect</button>
    </form>
  </main>
`;

app.querySelector('#connect')?.addEventListener('submit', (event) => {
  event.preventDefault();
  const input = app.querySelector<HTMLInputElement>('#addr');
  const value = input?.value.trim() ?? '';
  if (value) window.location.href = `http://${value}`;
});
