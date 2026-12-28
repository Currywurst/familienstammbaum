'use strict';
// Schreibt die Bau-Einstellungen für eine Ausgabe mit Updates. Aufruf: node release/konfig.js <besitzer/projekt> <öffentlicher Schlüssel>
const [repo, pubkey] = process.argv.slice(2);
if (!/^[\w.-]+\/[\w.-]+$/.test(repo || '')) throw new Error('Projekt fehlt');
const resources = { '../LICENSE': 'LICENSE.txt', '../release/LIZENZEN.txt': 'LIZENZEN.txt' };
console.log(JSON.stringify(pubkey
  ? { bundle: { createUpdaterArtifacts: true, resources }, plugins: { updater: { pubkey, endpoints: [`https://github.com/${repo}/releases/latest/download/latest.json`] } } }
  : { bundle: { resources } }));
