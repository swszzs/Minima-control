import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';

/**
 * 构建后处理：把 web/ 下的静态资源预压缩（zlib / DEFLATE），写入 web-embed/。
 * Rust 端 include_dir! 直接内嵌压缩产物，收到请求时用 miniz_oxide 现场解压后返回明文，
 * 不依赖 WebView2 对自定义协议 Content-Encoding 的处理，内嵌体积约为原始产物的 1/3。
 */
function embedCompressed(): Plugin {
  return {
    name: 'minima-embed-compressed',
    apply: 'build',
    closeBundle() {
      const root = __dirname;
      const outDir = path.resolve(root, 'web');
      const packDir = path.resolve(root, 'web-embed');
      if (!fs.existsSync(outDir)) return;
      fs.rmSync(packDir, { recursive: true, force: true });
      const walk = (dir: string): string[] =>
        fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
          const p = path.join(dir, e.name);
          return e.isDirectory() ? walk(p) : [p];
        });
      let raw = 0;
      let packed = 0;
      let count = 0;
      for (const file of walk(outDir)) {
        const rel = path.relative(outDir, file);
        const data = fs.readFileSync(file);
        const buf = zlib.deflateSync(data, { level: 9, memLevel: 9 });
        const target = path.join(packDir, `${rel}.z`);
        fs.mkdirSync(path.dirname(target), { recursive: true });
        fs.writeFileSync(target, buf);
        raw += data.length;
        packed += buf.length;
        count++;
      }
      // eslint-disable-next-line no-console
      console.log(`\n[embed-compressed] ${count} 个文件: ${(raw / 1024).toFixed(1)} kB -> ${(packed / 1024).toFixed(1)} kB (web-embed/)`);
    },
  };
}

export default defineConfig({
  base: './',
  plugins: [react(), embedCompressed()],
  build: {
    outDir: 'web',
    emptyOutDir: true,
    target: 'chrome110',
    cssCodeSplit: false,
    sourcemap: false,
    reportCompressedSize: true,
    rollupOptions: {
      output: {
        // 框架代码单独成块：业务页面按需懒加载时，React 运行时仍可长期缓存并保持稳定哈希
        manualChunks(id) {
          const norm = id.replace(/\\/g, '/');
          if (/node_modules\/(react|react-dom|scheduler)\//.test(norm)) return 'vendor-react';
          return undefined;
        },
      },
    },
  },
  server: {
    host: '127.0.0.1',
    port: 5183,
  },
});
