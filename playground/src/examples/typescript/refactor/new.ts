import EventEmitter from 'events';

type TaskPriority = 'low' | 'medium' | 'high' | 'critical';
type TaskStatus = 'pending' | 'in_progress' | 'completed' | 'cancelled';

interface Task {
  id: string;
  title: string;
  status: TaskStatus;
  priority: TaskPriority;
  createdAt: Date;
  updatedAt: Date;
  tags: string[];
}

interface TaskFilter {
  status?: TaskStatus;
  priority?: TaskPriority;
  tag?: string;
}

interface TaskStats {
  total: number;
  byStatus: Record<TaskStatus, number>;
  byPriority: Record<TaskPriority, number>;
}

export class TaskManager extends EventEmitter {
  private readonly store = new Map<string, Task>();
  private nextId = 1;

  create(title: string, priority: TaskPriority = 'medium', tags: string[] = []): Task {
    const now = new Date();
    const task: Task = {
      id: String(this.nextId++),
      title,
      status: 'pending',
      priority,
      createdAt: now,
      updatedAt: now,
      tags,
    };
    this.store.set(task.id, task);
    this.emit('task:created', task);
    return task;
  }

  updateStatus(id: string, status: TaskStatus): Task | undefined {
    const task = this.store.get(id);
    if (!task) return undefined;

    const previous = task.status;
    task.status = status;
    task.updatedAt = new Date();
    this.emit('task:status-changed', { task, previous, current: status });
    return task;
  }

  delete(id: string): boolean {
    const task = this.store.get(id);
    if (!task) return false;
    this.store.delete(id);
    this.emit('task:deleted', task);
    return true;
  }

  findById(id: string): Task | undefined {
    return this.store.get(id);
  }

  list(filter?: TaskFilter): Task[] {
    let tasks = Array.from(this.store.values());

    if (filter?.status) {
      tasks = tasks.filter((t) => t.status === filter.status);
    }
    if (filter?.priority) {
      tasks = tasks.filter((t) => t.priority === filter.priority);
    }
    if (filter?.tag) {
      tasks = tasks.filter((t) => t.tags.includes(filter.tag!));
    }

    return tasks;
  }

  getStats(): TaskStats {
    const tasks = Array.from(this.store.values());

    const byStatus: Record<TaskStatus, number> = {
      pending: 0,
      in_progress: 0,
      completed: 0,
      cancelled: 0,
    };
    const byPriority: Record<TaskPriority, number> = {
      low: 0,
      medium: 0,
      high: 0,
      critical: 0,
    };

    for (const task of tasks) {
      byStatus[task.status]++;
      byPriority[task.priority]++;
    }

    return { total: tasks.length, byStatus, byPriority };
  }
}
