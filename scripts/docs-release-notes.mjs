import {readFileSync} from "node:fs";
const report = JSON.parse(readFileSync(process.argv[2], "utf8"));
console.log("Refresh the embedded Appwrite documentation index.\n");
console.log(`${report.pages} pages, ${report.chunks} chunks (${report.chunks_embedded} embedded, ${report.chunks_reused} reused).`);
let changed = false;
for (const [key,label] of [["added","Added"],["changed","Updated"],["removed","Removed"]]){
  const pages = report.changes[key];
  if (!pages.length) continue;
  changed = true;
  console.log(`\n### ${label} (${pages.length})\n`);
  for (const {title,path} of pages){
    const text = (title || path).replace(/[\r\n]/g," ").replace(/[\\`*_\[\]<>#|]/g,"\\$&");
    const uri = path.split("/").map(part=>encodeURIComponent(part).replaceAll("(","%28").replaceAll(")","%29")).join("/");
    console.log(`- [${text}](https://appwrite.io/${uri})`);
  }
}
if(!changed) console.log("\nNo documentation pages were added, updated, or removed.");
