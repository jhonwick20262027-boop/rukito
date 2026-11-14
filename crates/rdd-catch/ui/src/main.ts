import { createApp } from "vue";

import App from "./App.vue";
import "./style.css";

const root = document.getElementById("app");
if (root !== null) createApp(App).mount(root);
