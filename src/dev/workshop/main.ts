import { mount } from 'svelte';
import '../../app.css';
import Workshop from './workshop.svelte';

const target = document.getElementById('workshop-root');
if (target) mount(Workshop, { target });
