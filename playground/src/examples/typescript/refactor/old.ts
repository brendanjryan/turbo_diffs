import EventEmitter from 'events';

interface Task {
  id: string;
  title: string;
  done: boolean;
  createdAt: Date;
}

export class TaskManager extends EventEmitter {
  private tasks: Task[] = [];
  private nextId = 1;

  addTask(title: string): Task {
    const task: Task = {
      id: String(this.nextId++),
      title,
      done: false,
      createdAt: new Date(),
    };
    this.tasks.push(task);
    this.emit('added', task);
    return task;
  }

  completeTask(id: string): boolean {
    const task = this.tasks.find((t) => t.id === id);
    if (!task) return false;
    task.done = true;
    this.emit('completed', task);
    return true;
  }

  removeTask(id: string): boolean {
    const idx = this.tasks.findIndex((t) => t.id === id);
    if (idx === -1) return false;
    const [removed] = this.tasks.splice(idx, 1);
    this.emit('removed', removed);
    return true;
  }

  getTasks(): Task[] {
    return [...this.tasks];
  }

  getPending(): Task[] {
    return this.tasks.filter((t) => !t.done);
  }

  getCompleted(): Task[] {
    return this.tasks.filter((t) => t.done);
  }

  getStats() {
    return {
      total: this.tasks.length,
      done: this.tasks.filter((t) => t.done).length,
      pending: this.tasks.filter((t) => !t.done).length,
    };
  }
}
