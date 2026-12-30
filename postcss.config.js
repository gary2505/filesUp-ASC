import autoprefixer from 'autoprefixer';
import tailwindcss from 'tailwindcss';
import { devTailwindCache } from './tools/dev-tailwind-cache.mjs';

export default ({ env }) => {
	const tailwind = tailwindcss();
	return {
		plugins: [env === 'development' ? devTailwindCache(tailwind) : tailwind, autoprefixer()]
	};
};
