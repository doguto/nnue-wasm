// node browser.js <chromium|firefox|webkit> <script>: succeeds when the script prints "ok".
const playwright = require('playwright');

async function main() {
  const [browserName, script] = process.argv.slice(2);
  const browser = await playwright[browserName].launch();
  const page = await browser.newPage();
  const result = new Promise((resolve, reject) => {
    page.on('console', (message) => {
      const text = message.text();
      console.log(text);
      if (text.startsWith('ok')) resolve();
      if (text.startsWith('FAILED')) reject(new Error(text));
    });
    page.on('pageerror', reject);
    setTimeout(() => reject(new Error('timeout')), 120000);
  });
  await page.addScriptTag({ path: script });
  await result;
  console.log(`${browserName} ${browser.version()}`);
  await browser.close();
}

main().then(
  () => process.exit(0),
  (error) => {
    console.error(error);
    process.exit(1);
  },
);
