// Downloads つようら王11micro to eval/ unless it is there.
const crypto = require('crypto');
const fs = require('fs');
const path = require('path');

const URL_BASE = 'https://image.nari-note.com/engine/20261201-a572de4/tsuyouraou-micro';
const SHA256 = {
  'nn.bin': '7f9545dbf73b87acf312146daabf59c4f17d0845c87d587fa19caed51707dddb',
  'progress.bin': 'a2d18f0564639c945b5d6469e9b437cd64a526ad4fbcef02ab1d8f547d08e5f1',
};
const directory = path.join(__dirname, 'eval');

module.exports = async function network() {
  fs.mkdirSync(directory, { recursive: true });
  for (const [name, sha256] of Object.entries(SHA256)) {
    const file = path.join(directory, name);
    if (fs.existsSync(file)) continue;
    const response = await fetch(`${URL_BASE}/${name}`);
    if (!response.ok) throw new Error(`${response.url}: ${response.status}`);
    const data = Buffer.from(await response.arrayBuffer());
    if (crypto.createHash('sha256').update(data).digest('hex') !== sha256) throw new Error(`${name}: the checksum differs`);
    fs.writeFileSync(file, data);
  }
  return directory;
};
