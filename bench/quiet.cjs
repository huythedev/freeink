// Loaded into the web versions while their page is measured: the window opens without taking the
// keyboard away from whoever uses the computer.
const {app,BrowserWindow}=require('electron');
app.dock?.hide();
BrowserWindow.prototype.show=BrowserWindow.prototype.showInactive;
BrowserWindow.prototype.focus=()=>{};
